mod added;
mod agenda;
mod calendars;
mod changes;
mod ics;
mod marks;
mod names;
mod reminders;
mod rooms;
mod store;
mod studyguide;
mod transfer;

use chrono::{DateTime, Utc};
use serde_json::json;
use std::io::{IsTerminal, Read};
use std::path::Path;
use std::process::ExitCode;
use calendars::Calendar;
use store::{Cache, Config, Paths, Why};

const HELP: &str = "\
Turku Classes: your upcoming classes from your calendar links.

Usage: todayclasses [COMMAND] [OPTIONS]

Commands:
  today                 Show the coming teaching days (default)
  next                  One line about the current or next class
  agenda --json         Agenda, courses and status as JSON (used by the widget)
  refresh               Download the timetable now
  status                Show the calendars and their last refresh
  courses               List courses; hidden ones are marked
  hide <TITLE>          Hide a course (with --calendar ID only in that calendar)
  show <TITLE>          Show a hidden course again
                        With --at, both are about a single class
  mark <TITLE>          Mark a class as important; --at says when it begins
  unmark <TITLE>        Remove the mark
  changes               What changed in the timetable during the last week
  export                Print a code with your added courses and what you have hidden
                        or marked as important (never the link)
  import                Read such a code from stdin (or --text) on another device

Calendars (up to 5; a link is saved only if it works):
  set-url               Set the link of the first calendar
  add-calendar          Add another calendar (--name, --colour, --mine)
  set-calendar <ID>     Change one (--link, --name, --colour, --mine); the id added
                        means the courses you added yourself (--colour, --mine)
  remove-calendar <ID>  Forget a calendar and its timetable
                        The link is asked for, or read from stdin. Don't write it in the
                        command: it is like a password, and commands are saved in the
                        shell's history and shown to other programs.

Added courses (besides the calendars):
  paste <NAME>          Add a timetable from stdin (or --text), one session per line:
                          tis 01.09.2026 08:15-09:45 AUR-C104, Aurum Rhodium
                        The same name replaces its earlier pasted timetable.
  offerings <LINK>      List the published offerings of a UTU or Åbo Akademi course page
  add-link <LINK>       Add a course from its study-guide page (--offering CODE to choose)
  added                 List added courses
  remove <ID|NAME>      Remove an added course
Added courses delete themselves after their last session. Linked courses are
re-checked against the study guide every three hours.

Options:
  --days <1-5>          How many teaching days to show (default: 2 in the terminal, 5 in JSON)
  --schedule <1-7>      With agenda --json: also every day of a week view, empty ones too
  --from <DAYS|next>    With --schedule: how many days from today it begins (default: 0); with next, from
                        the first day that has classes if the days from today have none
  --hidden              With agenda --json: the hidden classes too, marked as hidden
  --tz <ZONE>           Time zone such as Europe/Helsinki (default: settings, then system)
  --offline             Use the saved timetable; do not download
  --opened              Download unless the saved timetable is about a minute old
  --notify <MINUTES>    With agenda: send a desktop notification this long before each class
  --notify-changes      With agenda: send a desktop notification when the timetable changed
  --at <SECONDS>        With hide, show, mark and unmark: the start of the class (start_ts in the JSON)
  --take                With changes: only those not announced yet, and mark them announced
  --offering <CODE>     With add-link: which offering (code or id from offerings)
  --name <NAME>         With add-link: title to show instead of the course name;
                        with a calendar: its name
  --colour <COLOUR>     With a calendar: none, blue, violet, green, rose or teal
  --mine <yes|no>       With a calendar: whether these are your own classes. Reminders,
                        change notices and the countdown use only those
  --link -              With set-calendar: ask for its new link, or read it from stdin
  --link-file <FILE>    With set-url, add-calendar and set-calendar: read the link from
                        this private file (mode 0600) and delete the file
  --calendar <ID>       With hide and show: only in this calendar (see status)
  --text <TEXT>         With paste: the timetable text instead of stdin
  --json                Machine-readable output
  --                    What follows is not an option, such as a course name with -- in front
  -h, --help            This help
  -V, --version         Version

The timetable refreshes itself every 15 minutes when used, and retries
after one minute when a download fails.";

#[derive(Default)]
struct Opts {
    cmd: String,
    args: Vec<String>,
    days: Option<usize>,
    schedule: Option<i64>,
    from: i64,
    /// From the next classes, if the days from today have none.
    from_next: bool,
    hidden: bool,
    at: Option<i64>,
    tz: Option<String>,
    offline: bool,
    opened: bool,
    notify: Option<i64>,
    notify_changes: bool,
    take: bool,
    json: bool,
    now: Option<DateTime<Utc>>,
    offering: Option<String>,
    name: Option<String>,
    text: Option<String>,
    colour: Option<String>,
    mine: Option<bool>,
    link: Option<String>,
    link_file: Option<String>,
    calendar: Option<String>,
}

fn parse_args(mut it: impl Iterator<Item = String>) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut plain = false;
    while let Some(a) = it.next() {
        if plain || !a.starts_with('-') || a == "-" {
            match a.as_str() {
                "help" if o.cmd.is_empty() && !plain => o.cmd = a,
                _ if o.cmd.is_empty() => o.cmd = a,
                _ => o.args.push(a),
            }
            continue;
        }
        let mut val = |name: &str| it.next().ok_or_else(|| format!("{name} needs a value"));
        match a.as_str() {
            "--" => plain = true,
            "-h" | "--help" => o.cmd = "help".into(),
            "-V" | "--version" => o.cmd = "version".into(),
            "--json" => o.json = true,
            "--offline" => o.offline = true,
            "--opened" => o.opened = true,
            "--hidden" => o.hidden = true,
            "--notify-changes" => o.notify_changes = true,
            "--take" => o.take = true,
            "--days" => {
                let v = val("--days")?;
                let n: usize = v.parse().map_err(|_| format!("--days expects 1-5, got {v}"))?;
                o.days = Some(n.clamp(1, agenda::MAX_DAYS));
            }
            "--schedule" => {
                let v = val("--schedule")?;
                o.schedule = Some(v.parse::<i64>().map_err(|_| format!("--schedule expects 1-7, got {v}"))?.clamp(1, agenda::MAX_SCHEDULE));
            }
            "--from" => {
                let v = val("--from")?;
                o.from_next = v == "next";
                if !o.from_next {
                    o.from = v.parse::<i64>().map_err(|_| format!("--from expects a number of days or next, got {v}"))?.clamp(0, agenda::MAX_FROM);
                }
            }
            "--at" => o.at = Some(val("--at")?.parse().map_err(|_| "--at expects the start in seconds")?),
            "--tz" => o.tz = Some(val("--tz")?),
            "--offering" => o.offering = Some(val("--offering")?),
            "--name" => o.name = Some(val("--name")?),
            "--text" => o.text = Some(val("--text")?),
            "--colour" => o.colour = Some(calendars::check_colour(&val("--colour")?)?),
            "--link" => o.link = Some(val("--link")?),
            "--link-file" => o.link_file = Some(val("--link-file")?),
            "--calendar" => o.calendar = Some(val("--calendar")?),
            "--mine" => {
                o.mine = Some(match val("--mine")?.as_str() {
                    "yes" => true,
                    "no" => false,
                    v => return Err(format!("--mine expects yes or no, got {v}")),
                })
            }
            "--notify" => o.notify = Some(val("--notify")?.parse().map_err(|_| "--notify expects minutes")?),
            "--now" => {
                let v = val("--now")?;
                o.now = Some(DateTime::parse_from_rfc3339(&v).map_err(|e| format!("--now: {e}"))?.with_timezone(&Utc));
            }
            s if s.starts_with("--") => return Err(format!("unknown option {s}")),
            _ if o.cmd.is_empty() => o.cmd = a,
            _ => o.args.push(a), // "- 5 op" is text
        }
    }
    if o.cmd.is_empty() {
        o.cmd = "today".into();
    }
    Ok(o)
}

fn main() -> ExitCode {
    let o = match parse_args(std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned())) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("todayclasses: {e}\nTry todayclasses --help");
            return ExitCode::from(2);
        }
    };
    match run(&o) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            if o.json {
                println!("{}", json!({ "error": e }));
            } else {
                eprintln!("todayclasses: {e}");
            }
            ExitCode::FAILURE
        }
    }
}

fn run(o: &Opts) -> Result<(), String> {
    let p = Paths::new();
    p.create();
    p.protect();
    match o.cmd.as_str() {
        "help" => println!("{HELP}"),
        "version" => println!("todayclasses {}", env!("CARGO_PKG_VERSION")),
        "refresh" => {
            let now = Utc::now().timestamp();
            let cfg = Config::load(&p)?;
            if cfg.calendars.is_empty() {
                return refresh_added(o, &p, &cfg);
            }
            let tz = store::pick_tz(o.tz.as_deref(), &cfg)?;
            let caches = store::refresh(&p, &cfg, tz, Why::ByHand);
            let st = store::overall(&cfg, &caches);
            refresh_links(&p, &cfg, now, tz, Why::ByHand);
            let added = added::load(&p);
            let sessions = caches.iter().map(|c| c.occurrences.len()).sum::<usize>() + added.iter().map(|c| c.remaining(now)).sum::<usize>();
            let course_error = course_problem(&added);
            if o.json {
                println!("{}", json!({ "ok": st.last_error.is_none(), "status": st, "sessions": sessions, "course_error": course_error }));
            } else if let Some(e) = st.last_error {
                return Err(e);
            } else {
                println!("Timetable updated: {} to come.", changes::count(sessions));
                if let Some(e) = course_error {
                    println!("{e}.");
                }
                if let Some(w) = st.warning {
                    println!("{w}.");
                } else if st.skipped_events > 0 {
                    println!("{} calendar entries could not be read completely.", st.skipped_events);
                }
            }
        }
        "hide" | "show" => {
            let title = o.args.join(" ");
            if title.trim().is_empty() {
                return Err(format!("usage: todayclasses {} <TITLE>", o.cmd));
            }
            if let Some(start) = o.at {
                marks::set(&p, marks::HIDDEN, &title, start, o.cmd == "hide", Utc::now().timestamp())?;
                if o.json { println!("{}", json!({ "ok": true })) } else { println!("{} one class of {title}", if o.cmd == "hide" { "Hidden:" } else { "Shown:" }) }
                return Ok(());
            }
            let cfg = Config::load(&p)?;
            let known = || cfg.calendars.iter().map(|c| c.id.clone()).chain([calendars::ADDED.to_string()]);
            let ids: Vec<String> = known().filter(|id| o.calendar.as_ref().is_none_or(|c| c == id)).collect();
            if ids.is_empty() {
                return Err(no_calendar(o.calendar.as_deref().unwrap_or_default()));
            }
            store::change_hidden(&p, |hidden| {
                for id in &ids {
                    let titles = hidden.entry(id.clone()).or_default();
                    if o.cmd == "hide" { titles.insert(title.clone()); } else { titles.remove(&title); }
                }
            })?;
            if o.cmd == "hide" {
                changes::keep_only(&p, |c| c.course != title || !ids.contains(&c.calendar));
            }
            if o.json { println!("{}", json!({ "ok": true })) } else { println!("{} {title}", if o.cmd == "hide" { "Hidden:" } else { "Shown:" }) }
        }
        "mark" | "unmark" => {
            let title = o.args.join(" ");
            let (false, Some(start)) = (title.trim().is_empty(), o.at) else {
                return Err(format!("usage: todayclasses {} <TITLE> --at <SECONDS>", o.cmd));
            };
            marks::set(&p, marks::IMPORTANT, &title, start, o.cmd == "mark", Utc::now().timestamp())?;
            if o.json { println!("{}", json!({ "ok": true })) } else { println!("{} {title}", if o.cmd == "mark" { "Marked as important:" } else { "Mark removed:" }) }
        }
        "set-url" => cmd_set_url(o, &p)?,
        "add-calendar" => {
            let url = link_from(o, o.args.first())?;
            add_calendar(o, &p, url)?
        }
        "set-calendar" => cmd_set_calendar(o, &p)?,
        "remove-calendar" => cmd_remove_calendar(o, &p)?,
        "paste" => cmd_paste(o, &p)?,
        "offerings" => cmd_offerings(o)?,
        "add-link" => cmd_add_link(o, &p)?,
        "added" => cmd_added(o, &p)?,
        "remove" => cmd_remove(o, &p)?,
        "changes" => cmd_changes(o, &p)?,
        "export" => {
            let code = transfer::export(&p, Utc::now().timestamp())?;
            if o.json { println!("{}", json!({ "code": code })) } else { println!("{code}") }
        }
        "import" => {
            let text = read_stdin_or(&o.text, "Paste the code, then press Ctrl+D:")?;
            let done = transfer::import(&p, &text, Utc::now().timestamp())?;
            if o.json { println!("{}", json!({ "ok": true, "message": done.text() })) } else { println!("{}", done.text()) }
        }
        "today" | "agenda" | "next" | "courses" | "status" => show(o, &p)?,
        other => return Err(format!("unknown command {other}; see todayclasses --help")),
    }
    Ok(())
}

/// Reads the link from a file that only the user can read, and deletes the file. The widget
/// uses this, because Plasma can start programs only with a command line, which others can see.
/// The widget's file has a line "link=" with the link in hexadecimal, as its settings writer
/// would change some characters.
fn link_from_file(path: &Path) -> Result<String, String> {
    use std::os::unix::fs::MetadataExt;
    let failed = |e: std::io::Error| format!("cannot read the link: {e}");
    let m = std::fs::symlink_metadata(path).map_err(failed)?;
    if !m.is_file() || m.mode() & 0o077 != 0 || m.len() > 64 * 1024 {
        return Err("cannot read the link: the file must be an ordinary one that only you can open (mode 0600)".into());
    }
    let text = std::fs::read_to_string(path);
    std::fs::remove_file(path).map_err(|e| format!("cannot delete the file with the link: {e}"))?;
    let text = text.map_err(failed)?;
    let Some(hex) = text.lines().find_map(|l| l.strip_prefix("link=")) else { return Ok(text) };
    let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect();
    bytes.and_then(|b| String::from_utf8(b).ok()).ok_or("cannot read the link: the file is damaged".into())
}

/// A calendar link from --link-file, from an argument, or for "-" and without one from stdin.
fn link_from(o: &Opts, arg: Option<&String>) -> Result<String, String> {
    let mut raw = String::new();
    match (&o.link_file, arg.map(String::as_str)) {
        (Some(file), _) => raw = link_from_file(Path::new(file))?,
        (None, Some(u)) if u != "-" => raw = u.to_string(),
        _ if std::io::stdin().is_terminal() => {
            eprintln!("Paste the calendar link and press Enter:");
            std::io::stdin().read_line(&mut raw).map_err(|e| e.to_string())?;
        }
        _ => {
            std::io::stdin().take(64 * 1024).read_to_string(&mut raw).map_err(|e| e.to_string())?;
        }
    }
    let url = store::normalize_url(&raw);
    if url.is_empty() {
        return Err("no link given".into());
    }
    if !["https://", "file://"].iter().any(|s| url.starts_with(s)) {
        return Err("the link must start with https:// or webcal://".into());
    }
    Ok(url)
}

fn no_calendar(id: &str) -> String {
    format!("there is no calendar \"{id}\"; see todayclasses status")
}

fn apply_look(o: &Opts, c: &mut Calendar) -> Result<(), String> {
    if let Some(n) = &o.name {
        if n.trim().is_empty() {
            return Err("the name can't be empty".into());
        }
        c.name = n.trim().into();
    }
    c.colour = o.colour.clone().unwrap_or(std::mem::take(&mut c.colour));
    c.mine = o.mine.unwrap_or(c.mine);
    Ok(())
}

/// Tries a link and then puts it in the settings, so that a wrong one replaces nothing.
fn check_link(o: &Opts, p: &Paths, cfg: &Config, url: &str, id: &str) -> Result<Cache, String> {
    if let Some(c) = cfg.calendars.iter().find(|c| store::normalize_url(&c.url) == url && c.id != id) {
        return Err(format!("{} already has this link", c.name));
    }
    store::try_link(p, url, store::pick_tz(o.tz.as_deref(), cfg)?).map_err(|e| format!("{e}. The link was not saved"))
}

fn say_saved(o: &Opts, c: &Calendar, cache: Option<&Cache>) {
    let sessions = cache.map(|c| c.occurrences.len());
    if o.json {
        println!("{}", json!({ "ok": true, "id": c.id, "name": c.name, "sessions": sessions }));
    } else {
        println!("Saved {}{}", c.name, sessions.map_or(".".into(), |n| format!(": {} in the next 200 days.", changes::count(n))));
    }
}

fn add_calendar(o: &Opts, p: &Paths, url: String) -> Result<(), String> {
    let room = |cfg: &Config| {
        let full = cfg.calendars.len() >= calendars::MAX;
        if full { Err(format!("there can be at most {} calendars; remove one first", calendars::MAX)) } else { Ok(()) }
    };
    let cfg = Config::load(p)?;
    room(&cfg)?;
    apply_look(o, &mut calendars::new(&cfg.calendars, &cfg.added, &url))?;
    let cache = check_link(o, p, &cfg, &url, "")?;
    // The download took a while: into the settings as they are now.
    let c = Config::change(p, |cfg| {
        room(cfg)?;
        let mut c = calendars::new(&cfg.calendars, &cfg.added, &url);
        apply_look(o, &mut c)?;
        cfg.calendars.push(c.clone());
        Ok(c)
    })?;
    say_saved(o, &c, Some(&cache));
    Ok(())
}

fn cmd_set_url(o: &Opts, p: &Paths) -> Result<(), String> {
    let url = link_from(o, o.args.first())?;
    match Config::load(p)?.calendars.first() {
        Some(c) => set_calendar(o, p, &c.id, Some(url)),
        None => add_calendar(o, p, url),
    }
}

fn cmd_set_calendar(o: &Opts, p: &Paths) -> Result<(), String> {
    let id = o.args.first().ok_or("usage: todayclasses set-calendar <ID> [--link -] [--name NAME] [--colour COLOUR] [--mine yes|no]")?;
    if id != calendars::ADDED {
        let new = o.link.is_some() || o.link_file.is_some();
        let url = new.then(|| link_from(o, o.link.as_ref())).transpose()?;
        return set_calendar(o, p, id, url);
    }
    Config::change(p, |cfg| {
        cfg.added.colour = o.colour.clone().unwrap_or(std::mem::take(&mut cfg.added.colour));
        cfg.added.mine = o.mine.unwrap_or(cfg.added.mine);
        Ok(())
    })?;
    if o.mine == Some(false) {
        changes::keep_only(p, |c| c.calendar != calendars::ADDED);
    }
    if o.json { println!("{}", json!({ "ok": true })) } else { println!("Saved.") }
    Ok(())
}

fn set_calendar(o: &Opts, p: &Paths, id: &str, url: Option<String>) -> Result<(), String> {
    let cfg = Config::load(p)?;
    let mut now = cfg.calendars.iter().find(|c| c.id == id).cloned().ok_or_else(|| no_calendar(id))?;
    apply_look(o, &mut now)?;
    let cache = url.as_ref().map(|u| check_link(o, p, &cfg, u, id)).transpose()?;
    let (c, replaced) = Config::change(p, |cfg| {
        let c = cfg.calendars.iter_mut().find(|c| c.id == id).ok_or_else(|| no_calendar(id))?;
        apply_look(o, c)?;
        let replaced = url.as_ref().is_some_and(|u| *u != c.url);
        c.url = url.unwrap_or(std::mem::take(&mut c.url));
        Ok((c.clone(), replaced))
    })?;
    if replaced {
        store::forget(p, id)?;
    }
    if !c.mine {
        changes::keep_only(p, |x| x.calendar != id);
    }
    say_saved(o, &c, cache.as_ref());
    Ok(())
}

fn cmd_remove_calendar(o: &Opts, p: &Paths) -> Result<(), String> {
    let id = o.args.first().ok_or("usage: todayclasses remove-calendar <ID>")?;
    let gone = Config::change(p, |cfg| {
        let i = cfg.calendars.iter().position(|c| c.id == *id).ok_or_else(|| no_calendar(id))?;
        Ok(cfg.calendars.remove(i))
    })?;
    // A later calendar may get the same id.
    store::change_hidden(p, |hidden| { hidden.remove(id); })?;
    store::forget(p, id)?;
    if o.json { println!("{}", json!({ "ok": true })) } else { println!("Removed {}.", gone.name) }
    Ok(())
}

fn show(o: &Opts, p: &Paths) -> Result<(), String> {
    let cfg = Config::load(p)?;
    let tz = store::pick_tz(o.tz.as_deref(), &cfg)?;
    let now = o.now.unwrap_or_else(Utc::now);
    let online = !o.offline && o.now.is_none();
    let why = if o.opened { Why::Opened } else { Why::Time };
    let caches = if online { store::refresh(p, &cfg, tz, why) } else { store::load_all(p, &cfg) };
    let status = store::overall(&cfg, &caches);
    let added_list = if online {
        refresh_links(p, &cfg, now.timestamp(), tz, why);
        added::prune(p, now.timestamp())
    } else {
        added::load(p)
    };
    let mut hidden = store::load_hidden(p);
    let calendars_json: Vec<_> = cfg
        .calendars
        .iter()
        .zip(&caches)
        .map(|(c, k)| json!({ "id": c.id, "name": c.name, "colour": c.colour, "mine": c.mine, "host": store::url_host(&c.url), "sessions": k.occurrences.len(), "last_success": k.status.last_success, "last_error": k.status.last_error, "warning": k.status.warning }))
        .collect();
    let mut sources: Vec<agenda::Source> = cfg
        .calendars
        .iter()
        .zip(caches)
        .map(|(c, k)| agenda::Source { id: c.id.clone(), name: c.name.clone(), colour: c.colour.clone(), mine: c.mine, hidden: hidden.remove(&c.id).unwrap_or_default(), occurrences: k.occurrences, ..Default::default() })
        .collect();
    sources.push(agenda::Source {
        id: calendars::ADDED.into(),
        name: "Added courses".into(),
        colour: cfg.added.colour.clone(),
        mine: cfg.added.mine,
        hidden: hidden.remove(calendars::ADDED).unwrap_or_default(),
        occurrences: added::occurrences(&added_list),
        ..Default::default()
    });
    let [important, hidden_classes] = [marks::IMPORTANT, marks::HIDDEN].map(|f| std::rc::Rc::new(marks::load(p, f)));
    for s in &mut sources {
        s.important = important.clone();
        s.hidden_classes = hidden_classes.clone();
    }
    // The newest text of each class.
    for c in changes::recent(p, now.timestamp()) {
        if let Some(s) = sources.iter_mut().find(|s| s.id == c.calendar) {
            s.changes.extend(c.classes.into_iter().map(|x| ((c.course.clone(), x.start), x.line)));
        }
    }
    let mut course_list = agenda::courses(&sources, now, tz);
    for c in course_list.iter_mut().filter(|c| c.calendar == calendars::ADDED) {
        if let Some(a) = added_list.iter().find(|a| a.title == c.title) {
            c.added_id = Some(a.id.clone());
            c.origin = a.source.clone();
        }
    }
    let added_json: Vec<_> = added_list.iter().map(|a| added_summary(a, now.timestamp())).collect();
    let max_days = o.days.unwrap_or(if o.json || o.cmd == "next" { agenda::MAX_DAYS } else { 2 });
    let days = agenda::build_days(&sources, false, o.hidden, now, tz, max_days);
    // Apart, because days with only other people's classes would push them out of `days`.
    let mine_days = agenda::build_days(&sources, true, false, now, tz, agenda::MAX_DAYS);

    if let Some(min) = o.notify {
        reminders::notify_due(p, &mine_days, now, min, |summary, body| reminders::desktop_notification("--category=reminder", summary, body));
    }
    if o.notify_changes {
        changes::announce(p, now.timestamp(), |list| list.iter().all(|n| reminders::desktop_notification("--category=calendar", &n.summary, &n.body)));
    }

    if o.json {
        let hidden_json = agenda::hidden_list(&sources, now, tz);
        let out = match o.cmd.as_str() {
            "courses" => json!({ "courses": course_list, "hidden": hidden_json, "added": added_json }),
            "next" => json!({ "next": agenda::next_item(&mine_days) }),
            "status" => json!({ "has_url": !cfg.calendars.is_empty(), "timezone": tz.name(), "status": status, "calendars": calendars_json, "max_calendars": calendars::MAX, "added_look": cfg.added, "has_courses": !added_list.is_empty() }),
            _ => json!({
                "now": now.timestamp(),
                "timezone": tz.name(),
                "has_url": !cfg.calendars.is_empty(),
                "status": status,
                "calendars": calendars_json,
                "max_calendars": calendars::MAX,
                "added_look": cfg.added,
                "days": days,
                "hidden": hidden_json,
                "mine_days": mine_days,
                "names": agenda::names(&sources),
                "next": agenda::next_item(&mine_days),
                "has_courses": !added_list.is_empty(),
                "courses": course_list,
                "added": added_json,
                "schedule": o.schedule.map(|n| if o.from_next {
                    agenda::next_schedule(&sources, o.hidden, now, tz, n)
                } else {
                    agenda::build_schedule(&sources, o.hidden, now, tz, o.from, n)
                }),
            }),
        };
        println!("{out}");
        return Ok(());
    }

    let color = std::io::stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    let paint = |code: &str, s: &str| if color { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() };
    match o.cmd.as_str() {
        "status" => {
            println!("Time zone:  {}", tz.name());
            let fmt = |t: Option<i64>| t.map(|t| ics::at(t, tz).format("%-d.%-m.%Y %H:%M").to_string()).unwrap_or_else(|| "never".into());
            if cfg.calendars.is_empty() {
                println!("Calendars:  none yet (todayclasses set-url)");
            }
            let look = |colour: &str, mine: bool| format!("{}{}", if colour.is_empty() { String::new() } else { format!(", {colour}") }, if mine { "" } else { ", only shown" });
            for (c, k) in cfg.calendars.iter().zip(&calendars_json) {
                println!("\n[{}] {}{}", c.id, c.name, look(&c.colour, c.mine));
                println!("    {}, updated {}, {}", store::url_host(&c.url), fmt(k["last_success"].as_i64()), changes::count(k["sessions"].as_u64().unwrap_or(0) as usize));
                if let Some(e) = k["last_error"].as_str() {
                    println!("    Last error: {e}");
                }
                if let Some(w) = k["warning"].as_str() {
                    println!("    {w}");
                }
            }
            if !added_list.is_empty() {
                println!("\n[{}] Added courses{}\n    {} courses", calendars::ADDED, look(&cfg.added.colour, cfg.added.mine), added_list.len());
            }
        }
        "courses" => {
            for c in &course_list {
                let origin = if c.origin == "subscription" { if cfg.calendars.len() > 1 { format!("  [{}]", c.calendar_name) } else { String::new() } } else { format!("  [{}]", c.origin) };
                let line = format!("{}  ({} left){origin}", c.title, c.sessions);
                println!("{}", if c.hidden { paint("2", &format!("{line}  [hidden]")) } else { line });
            }
        }
        "next" => match agenda::next_item(&mine_days) {
            Some(i) if i.ongoing => println!("Now: {} until {}{}", i.title, i.end, loc(&i.location)),
            Some(i) => {
                // Calendar days from a day ahead, as in the headings.
                let secs = i.start_ts - now.timestamp();
                let away = mine_days.iter().find(|d| d.items.iter().any(|x| x.start_ts == i.start_ts && x.title == i.title)).map_or(0, |d| d.days_away);
                let when = if secs > 86400 && away > 1 { format!("in {away} days") } else { relative(secs) };
                println!("{when} {} {}{}", i.start, i.title, loc(&i.location))
            }
            None => println!("No upcoming classes"),
        },
        _ => {
            if cfg.calendars.is_empty() && added_list.is_empty() {
                println!("No calendar link yet. Add one with: todayclasses set-url");
                return Ok(());
            }
            if let Some(e) = &status.last_error {
                eprintln!("{}", paint("33", &format!("Could not update: {e}")));
            } else if let Some(w) = &status.warning {
                eprintln!("{}", paint("33", w));
            }
            if days.is_empty() {
                println!("No upcoming classes.");
            }
            for (i, d) in days.iter().enumerate() {
                if i > 0 {
                    println!();
                }
                println!("{}", paint("1;33", &d.heading));
                for it in &d.items {
                    let time = if it.all_day { "ALL DAY".to_string() } else if it.ongoing { format!("NOW–{}", it.end) } else { format!("{}–{}", it.start, it.end) };
                    let mut title = it.title.clone();
                    if it.cancelled {
                        title = format!("{title} (cancelled)");
                    }
                    let room = if it.location.is_empty() { String::new() } else { paint("2", &format!("  {}", it.location)) };
                    let title = if it.cancelled { paint("9", &title) } else { title };
                    let title = if it.mine { title } else { format!("{title} [{}]", it.calendars.join(", ")) };
                    println!("  {}  {title}{room}", paint("36", &format!("{time:<11}")));
                }
            }
        }
    }
    Ok(())
}

fn read_stdin_or(text: &Option<String>, hint: &str) -> Result<String, String> {
    if let Some(t) = text {
        return Ok(t.clone());
    }
    if std::io::stdin().is_terminal() {
        eprintln!("{hint}");
    }
    let mut s = String::new();
    std::io::stdin().read_to_string(&mut s).map_err(|e| e.to_string())?;
    Ok(s)
}

fn fmt_day(ts: i64) -> String {
    ics::at(ts, store::system_tz()).format("%-d.%-m.%Y").to_string()
}

fn added_summary(a: &added::AddedCourse, now: i64) -> serde_json::Value {
    json!({
        "id": a.id,
        "title": a.title,
        "source": a.source,
        "offering": a.offering,
        "university": a.university,
        "link": a.link,
        "remaining": a.remaining(now),
        "last_end": a.last_end(),
        "check_error": a.check_error,
    })
}

fn cmd_paste(o: &Opts, p: &Paths) -> Result<(), String> {
    let title = o.name.clone().unwrap_or_else(|| o.args.join(" ")).trim().to_string();
    if title.is_empty() {
        return Err("give the course name: todayclasses paste <NAME> < timetable.txt".into());
    }
    let text = read_stdin_or(&o.text, "Paste one class per line, then press Ctrl+D:")?;
    let cfg = Config::load(p)?;
    let tz = store::pick_tz(o.tz.as_deref(), &cfg)?;
    let sessions = added::parse_pasted(&text, tz)?;
    let now = Utc::now().timestamp();
    let total = sessions.len();
    let upcoming = sessions.iter().filter(|s| s.end > now).count();
    if upcoming == 0 {
        return Err("all of these classes are already over".into());
    }
    let id = added::short_id("p", &title);
    let replaced = added::modify(p, now, |list| {
        let before = list.len();
        list.retain(|c| !(c.source == "pasted" && c.title.to_lowercase() == title.to_lowercase()));
        let replaced = list.len() < before;
        list.push(added::AddedCourse {
            id: id.clone(),
            title: title.clone(),
            source: "pasted".into(),
            link: None,
            realisation_id: None,
            offering: String::new(),
            university: String::new(),
            sessions,
            added: now,
            checked: now,
            check_error: None,
        });
        Ok(replaced)
    })?;
    if o.json {
        println!("{}", json!({ "ok": true, "id": id, "title": title, "sessions": total, "upcoming": upcoming, "replaced": replaced }));
    } else {
        println!("{} {title}: {}, {upcoming} still to come.", if replaced { "Replaced" } else { "Added" }, changes::count(total));
    }
    Ok(())
}

fn cmd_offerings(o: &Opts) -> Result<(), String> {
    let link = o.args.first().ok_or("usage: todayclasses offerings <COURSE LINK>")?;
    let found = studyguide::offerings(link)?;
    let offs = &found.offerings;
    let also = studyguide::also_checked(&found);
    if o.json {
        println!("{}", json!({ "offerings": offs, "also_checked": also }));
        return Ok(());
    }
    if offs.is_empty() {
        println!("No offerings are published for this course right now.");
    }
    if let Some(a) = &also {
        println!("{a}");
    }
    for x in offs {
        let when = match (x.first, x.last) {
            (Some(a), Some(b)) => format!("{} – {}", fmt_day(a), fmt_day(b)),
            _ => "no published classes".into(),
        };
        println!("{:<16} {}  [{}]", x.code, x.name, x.university);
        println!("{:<16} {} to come · {when}", "", changes::count(x.upcoming));
    }
    if offs.iter().filter(|x| x.upcoming > 0).count() > 1 {
        println!("\nAdd one with: todayclasses add-link '{link}' --offering CODE");
    }
    Ok(())
}

fn cmd_add_link(o: &Opts, p: &Paths) -> Result<(), String> {
    let link = o.args.first().ok_or("usage: todayclasses add-link <COURSE LINK> [--offering CODE]")?;
    let found = studyguide::offerings(link)?;
    let x = studyguide::choose(&found.offerings, o.offering.as_deref()).map_err(|e| match studyguide::also_checked(&found) {
        Some(a) => format!("{}. {a}", e.trim_end_matches('.')),
        None => e,
    })?;
    if x.upcoming == 0 {
        return Err(format!("{} has no classes to come", x.code));
    }
    let now = Utc::now().timestamp();
    let title = o.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| x.course.clone());
    let id = added::short_id("l", &format!("{}/{}", x.university, x.realisation_id));
    let course = added::AddedCourse {
        id: id.clone(),
        title: title.clone(),
        source: "link".into(),
        link: Some(x.link.clone()),
        realisation_id: Some(x.realisation_id.clone()),
        offering: [x.code.as_str(), x.name.as_str()].iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" · "),
        university: x.university.clone(),
        sessions: x.sessions.clone(),
        added: now,
        checked: now,
        check_error: None,
    };
    added::modify(p, now, |list| {
        list.retain(|c| c.id != id);
        list.push(course);
        Ok(())
    })?;
    if o.json {
        println!("{}", json!({ "ok": true, "id": id, "title": title, "sessions": x.sessions.len(), "upcoming": x.upcoming }));
    } else {
        println!("Added {title} ({}, {}): {} to come.", x.code, x.university, changes::count(x.upcoming));
    }
    Ok(())
}

fn cmd_added(o: &Opts, p: &Paths) -> Result<(), String> {
    let now = Utc::now().timestamp();
    let list = added::prune(p, now);
    if o.json {
        println!("{}", json!({ "added": list.iter().map(|a| added_summary(a, now)).collect::<Vec<_>>() }));
        return Ok(());
    }
    if list.is_empty() {
        println!("No added courses. Use todayclasses paste or todayclasses add-link.");
    }
    for a in &list {
        let src = if a.source == "link" { format!("{} link", a.university) } else { "pasted".into() };
        println!("{}  {}  ({src}, {} left, until {})", a.id, a.title, a.remaining(now), fmt_day(a.last_end()));
        if let Some(e) = &a.check_error {
            println!("{:<12}last check: {e}", "");
        }
    }
    Ok(())
}

fn cmd_remove(o: &Opts, p: &Paths) -> Result<(), String> {
    let key = o.args.join(" ").trim().to_string();
    if key.is_empty() {
        return Err("usage: todayclasses remove <ID or NAME>".into());
    }
    let now = Utc::now().timestamp();
    let removed = added::modify(p, now, |list| {
        let before = list.len();
        list.retain(|c| c.id != key && c.title.to_lowercase() != key.to_lowercase());
        Ok(before - list.len())
    })?;
    if removed == 0 {
        return Err(format!("no added course \"{key}\"; see todayclasses added"));
    }
    let left: std::collections::BTreeSet<String> = added::load(p).into_iter().map(|c| c.title).collect();
    changes::keep_only(p, |c| c.calendar != calendars::ADDED || left.contains(&c.course));
    marks::keep_only(p, &store::titles(p));
    if o.json { println!("{}", json!({ "ok": true, "removed": removed })) } else { println!("Removed {key}.") }
    Ok(())
}

fn cmd_changes(o: &Opts, p: &Paths) -> Result<(), String> {
    let now = Utc::now().timestamp();
    if o.take {
        let mut any = false;
        changes::announce(p, now, |list| {
            if o.json {
                println!("{}", json!({ "notices": list }));
            } else {
                list.iter().for_each(|n| println!("{}\n{}\n", n.summary, n.body));
            }
            any = true;
            true
        });
        if o.json && !any {
            println!("{}", json!({ "notices": [] }));
        }
        return Ok(());
    }
    let list = changes::recent(p, now);
    if o.json {
        println!("{}", json!({ "changes": list }));
        return Ok(());
    }
    if list.is_empty() {
        println!("Nothing has changed during the last week.");
    }
    for c in &list {
        println!("{}  {}", fmt_day(c.at), c.summary);
        c.lines.iter().for_each(|l| println!("            {l}"));
    }
    Ok(())
}

/// The first added course that couldn't be checked, and why.
fn course_problem(courses: &[added::AddedCourse]) -> Option<String> {
    courses.iter().find_map(|c| c.check_error.as_ref().map(|e| format!("{}: {e}", c.title)))
}

/// Refreshes by hand when there is no calendar: the courses from a study guide are checked again.
fn refresh_added(o: &Opts, p: &Paths, cfg: &Config) -> Result<(), String> {
    let courses = added::load(p);
    if courses.is_empty() {
        return Err("there is no calendar or course to refresh yet".into());
    }
    if !courses.iter().any(|c| c.source == "link") {
        return Err("nothing to refresh: pasted courses stay as they were pasted".into());
    }
    let now = Utc::now().timestamp();
    refresh_links(p, cfg, now, store::pick_tz(o.tz.as_deref(), cfg)?, Why::ByHand);
    let courses = added::load(p);
    if let Some(e) = course_problem(&courses) {
        return Err(e);
    }
    let left: usize = courses.iter().map(|c| c.remaining(now)).sum();
    if o.json { println!("{}", json!({ "ok": true, "sessions": left })) } else { println!("Courses checked: {} to come.", changes::count(left)) }
    Ok(())
}

/// Re-reads linked courses from the study guide, at most as often as `why` allows.
fn refresh_links(p: &Paths, cfg: &Config, now: i64, tz: chrono_tz::Tz, why: Why) {
    let every = |c: &added::AddedCourse| match why {
        Why::ByHand => added::BY_HAND,
        Why::Opened if c.check_error.is_none() => added::OPENED,
        _ => added::LINK_RECHECK,
    };
    let due: Vec<added::AddedCourse> = added::load(p)
        .into_iter()
        .filter(|c| c.source == "link" && c.link.is_some() && now - c.checked >= every(c))
        .collect();
    if due.is_empty() {
        return;
    }
    // Only one copy checks at a time; others carry on with the saved classes.
    let Some(_guard) = store::lock(p, "links.lock", why == Why::ByHand) else { return };
    let mut results = Vec::new();
    let began = std::time::Instant::now();
    for c in due {
        if began.elapsed().as_secs() > 30 {
            break; // the others next time: the timetable is waiting
        }
        let r = studyguide::offerings(c.link.as_deref().unwrap()).and_then(|found| {
            found.offerings.into_iter()
                .find(|x| Some(&x.realisation_id) == c.realisation_id.as_ref() && x.university == c.university)
                .ok_or_else(|| "this offering is no longer published; keeping the saved classes".to_string())
        });
        results.push((c.id, r));
    }
    let hidden = store::load_hidden(p).remove(calendars::ADDED).unwrap_or_default();
    let mut changed = Vec::new();
    let saved = added::modify(p, now, |list| {
        for (id, r) in results {
            let Some(c) = list.iter_mut().find(|c| c.id == id) else { continue };
            c.checked = now;
            match r {
                Ok(x) if !x.sessions.is_empty() => {
                    let before = added::occurrences(std::slice::from_ref(c));
                    c.sessions = x.sessions;
                    c.check_error = None;
                    let after = added::occurrences(std::slice::from_ref(c));
                    let news = changes::compare(&before, &after, &hidden, now, i64::MAX, tz);
                    changed.extend(news.into_iter().map(|x| changes::Change { calendar: calendars::ADDED.into(), ..x }));
                }
                Ok(_) => c.check_error = Some("the study guide lists no classes now; keeping the saved ones".into()),
                Err(e) => {
                    // Network trouble: try again in an hour rather than three.
                    c.checked = now - added::LINK_RECHECK + 3600;
                    c.check_error = Some(e);
                }
            }
        }
        Ok(())
    });
    if saved.is_ok() {
        marks::follow(p, &changed);
    }
    if saved.is_ok() && cfg.added.mine {
        changes::record(p, changed, now);
    }
}

fn loc(l: &str) -> String {
    if l.is_empty() { String::new() } else { format!(" · {l}") }
}

fn relative(secs: i64) -> String {
    let m = (secs + 59) / 60;
    match m {
        ..=0 => "now".into(),
        1..=59 => format!("in {m} min"),
        60..=1439 => format!("in {}h {:02}min", m / 60, m % 60),
        _ => format!("in {} days", m / 1440),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Result<Opts, String> {
        parse_args(list.iter().map(|s| s.to_string()))
    }

    #[test]
    fn options_end_at_two_dashes() {
        let o = args(&["hide", "--calendar", "1", "--", "--json", "--"]).unwrap();
        assert_eq!((o.cmd.as_str(), o.args.join(" ").as_str(), o.json, o.calendar.as_deref()), ("hide", "--json --", false, Some("1")));
        let o = args(&["hide", "--json", "help"]).unwrap();
        assert_eq!((o.cmd.as_str(), o.args.len(), o.json), ("hide", 1, true));
        assert_eq!((args(&["help"]).unwrap().cmd.as_str(), args(&["add-link", "-h"]).unwrap().cmd.as_str(), args(&[]).unwrap().cmd.as_str()), ("help", "help", "today"));
        assert_eq!(args(&["add-calendar", "-"]).unwrap().args, ["-"]);
        assert!(args(&["hide", "--Kurssi"]).is_err() && args(&["--name"]).is_err());
    }

    #[test]
    fn a_link_file_is_private_and_deleted() {
        use std::os::unix::fs::PermissionsExt;
        let f = std::env::temp_dir().join(format!("todayclasses-link-{}", std::process::id()));
        let write = |text: &str, mode| {
            let _ = std::fs::remove_file(&f);
            std::fs::write(&f, text).unwrap();
            std::fs::set_permissions(&f, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        write("[General]\nlink=68747470733a2f2f612e666920c3a4\n", 0o600);
        assert_eq!((link_from_file(&f), f.exists()), (Ok("https://a.fi ä".into()), false));
        write("https://a.fi/x", 0o600);
        assert_eq!(link_from_file(&f), Ok("https://a.fi/x".into()));
        for damaged in ["link=6", "link=zz", "link=ää"] {
            write(damaged, 0o600);
            assert!(link_from_file(&f).unwrap_err().contains("damaged"));
        }
        // Someone else's file, or something else, is left alone.
        write("https://a.fi/x", 0o644);
        assert!(link_from_file(&f).is_err() && f.exists());
        std::fs::remove_file(&f).unwrap();
        assert!(link_from_file(&std::env::temp_dir()).is_err() && link_from_file(&f).is_err());
    }
}
