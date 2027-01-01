.pragma library

// Quotes one argument for /bin/sh.
function shq(s) {
    return "'" + String(s).replace(/'/g, "'\\''") + "'";
}

// Shell command for the helper. ~/.local/bin comes first because Plasma's
// own PATH often lacks it.
function command(args) {
    return 'PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH" todayclasses ' + args.map(shq).join(" ");
}

// The UTF-8 bytes of a text as hexadecimal digits.
function hex(s) {
    return encodeURIComponent(s).replace(/%([0-9A-F]{2})|(.)/g, (m, code, c) => (code || c.charCodeAt(0).toString(16)).toLowerCase());
}

// For Kirigami's messages, which would show a text with tags as HTML: an invisible
// character after each "<" keeps it from being a tag.
function plain(s) {
    return String(s).replace(/</g, "<\u200b");
}

// Parses the helper's output; returns {data} or {error}.
function parse(code, stdout, stderr) {
    if (code === 127) {
        return { error: "The todayclasses program was not found. Run install.sh to install it." };
    }
    try {
        const data = JSON.parse(stdout);
        if (data && data.error && data.days === undefined && data.courses === undefined) {
            return { error: data.error };
        }
        return { data: data };
    } catch (e) {
        const msg = (stderr || "").trim() || (stdout || "").trim() || ("exit code " + code);
        return { error: msg };
    }
}

// The colours a calendar can have (as in the program), each with a light-theme and a dark-theme shade.
const calendarColours = {
    blue: ["#1c6fd1", "#74b4ff"],
    violet: ["#6d3fd1", "#b197fc"],
    green: ["#4d7c0f", "#a9d65c"],
    rose: ["#c2255c", "#f783ac"],
    teal: ["#0f766e", "#2dd4bf"]
};

function calendarColour(name, dark) {
    const c = calendarColours[name];
    return c ? c[dark ? 1 : 0] : "transparent";
}

function pad(n) {
    return n < 10 ? "0" + n : String(n);
}

function clock(ts) {
    const d = new Date(ts * 1000);
    return pad(d.getHours()) + ":" + pad(d.getMinutes());
}

// "19:23" today, "5.1. 19:23" on another day
function when(ts) {
    const d = new Date(ts * 1000);
    const today = d.toDateString() === new Date().toDateString();
    return (today ? "" : d.getDate() + "." + (d.getMonth() + 1) + ". ") + clock(ts);
}

// "in 25 min", "in 2 h 05 min"
function relative(secs) {
    const m = Math.max(0, Math.ceil(secs / 60));
    if (m < 1) return "now";
    if (m < 60) return "in " + m + " min";
    return "in " + Math.floor(m / 60) + " h " + pad(m % 60) + " min";
}

// Short badge text: "25m", "3h". Whole hours that are left: "2h" for 1 h 30 min would make one late.
function badge(secs) {
    const m = Math.max(0, Math.ceil(secs / 60));
    if (m < 60) return m + "m";
    return Math.floor(m / 60) + "h";
}

// "11.1.", or "11.1.2027" when that isn't the year now
function date(ts, year) {
    const d = new Date(ts * 1000);
    return longDate(d.getFullYear() + "-" + (d.getMonth() + 1) + "-" + d.getDate(), year);
}

// "2027-01-31" and 1 → "2027-02-01"
function dayAfter(iso, days) {
    const [y, m, d] = iso.split("-").map(Number);
    return new Date(Date.UTC(y, m - 1, d + days)).toISOString().slice(0, 10);
}

// The ISO number of the week, as in Finnish calendars: the one of its Thursday. "2027-01-05" -> 1
function weekNumber(iso) {
    const [y, m, d] = iso.split("-").map(Number);
    const day = new Date(Date.UTC(y, m - 1, d));
    day.setUTCDate(d + 4 - (day.getUTCDay() || 7));
    return Math.ceil(((day - Date.UTC(day.getUTCFullYear(), 0, 1)) / 86400000 + 1) / 7);
}
function isMonday(iso) {
    const [y, m, d] = iso.split("-").map(Number);
    return new Date(Date.UTC(y, m - 1, d)).getUTCDay() === 1;
}

// "2027-01-05" -> "5.1."
function shortDate(iso) {
    const p = iso.split("-").map(Number);
    return p[2] + "." + p[1] + ".";
}

// Plain text for a tooltip that also has colors.
function styled(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "<br>");
}

// "2027-01-05" -> "5.1.", or "5.1.2027" when that isn't the year now
function longDate(iso, year) {
    return shortDate(iso) + (Number(iso.slice(0, 4)) === (year || new Date().getFullYear()) ? "" : iso.slice(0, 4));
}

// The days to draw in the week view. A weekend day without classes can be a thin line or left out;
// one that has a class is always a whole day. At the end, lines would look like a scrollbar.
function weekDays(days, weekend) {
    const out = [];
    for (const d of days || []) {
        const small = d.weekend && d.items.length === 0 && weekend !== "show";
        if (!small || weekend !== "hide")
            out.push(Object.assign({}, d, { line: small }));
    }
    while (out.length > 0 && out[out.length - 1].line)
        out.pop();
    return out;
}

// Where to break a word so that `fits` accepts the part before it: after its own hyphen or slash, or else before
// a consonant and a vowel, as in Finnish. 0 if nowhere. Codes such as "DTEK2042" stay whole. When two parts are enough,
// before a word that course names often end with, or else nearest to the middle: "Tutkimus-menetelmät", not "Tutkimusmene-telmät".
const LAST_WORDS = /^(seminaar|menetelm|tekniik|tie[dt]e|harjoitu|perust|suunnittel|järjestelm|tutkimu|kurssi|kemia|fysiikka|biologia|historia|teoria|työ)/i;
function breakPoint(word, fits) {
    const vowel = c => "aeiouyåäöéü".includes(c.toLowerCase());
    const letter = c => c.toLowerCase() !== c.toUpperCase();
    const best = good => {
        const at = [];
        for (let i = word.length - 3; i >= 3; i--)
            if (good(i) && fits(word.slice(0, i)))
                at.push(i);
        const off = i => LAST_WORDS.test(word.slice(i)) ? 0 : 1 + Math.abs(i - word.length / 2);
        const two = at.filter(i => fits(word.slice(i))).sort((a, b) => off(a) - off(b));
        return two[0] || at[0] || 0;
    };
    return best(i => "-–/".includes(word[i - 1]))
        || (/[0-9]/.test(word) ? 0 : best(i => letter(word[i - 1]) && letter(word[i]) && !vowel(word[i]) && vowel(word[i + 1])));
}

// A name for a narrow box: { text, scale }. A little smaller when that keeps its words whole, but not so that it is seen. Otherwise words that
// are longer than a line get soft hyphens, which are only seen where a line ends. `fits` takes a text and a scale.
function wholeWords(name, fits) {
    const words = name.split(" ");
    for (const scale of [1, 0.95])
        if (words.every(w => fits(w, scale)))
            return { text: name, scale: scale };
    return { text: broken(name, w => fits(w, 1)), scale: 1 };
}

// `name` with soft hyphens in its words that are longer than a line.
function broken(name, fits) {
    return name.split(" ").map(w => {
        let out = "", rest = w;
        while (!fits(rest)) {
            const at = breakPoint(rest, p => fits(p + "-"));
            if (at === 0)
                break;
            out += rest.slice(0, at) + ("-–/".includes(rest[at - 1]) ? "\u200b" : "\u00ad");
            rest = rest.slice(at);
        }
        return out + rest;
    }).join(" ");
}

// How many lines it then takes. A word that is too long takes one more.
function lineCount(text, fits) {
    let count = 0;
    for (const part of text.replace(/\u00ad/g, "-\n").replace(/\u200b/g, "\n").split("\n")) {
        let line = "";
        count++;
        for (const word of part.split(" ")) {
            if (line !== "" && !fits(line + " " + word)) {
                count++;
                line = "";
            }
            line = line === "" ? word : line + " " + word;
            if (!fits(word))
                count++;
        }
    }
    return count;
}

// A name for the very narrow box of a class that shares its time with others: { text, scale, more }, where `more` is how many
// of the `spare` lines below it needs besides its own `lines`. Here a whole name matters more than even text, so first
// it gets up to 15% smaller, and then it takes the spare lines.
function narrowName(name, lines, spare, fits) {
    for (let more = 0; more <= spare; more++)
        for (const scale of [1, 0.95, 0.9, 0.85]) {
            const text = broken(name, w => fits(w, scale));
            if (lineCount(text, w => fits(w, scale)) <= lines + more)
                return { text: text, scale: scale, more: more };
        }
    // On a single line, a hyphen would only take the place of a letter.
    return { text: lines + spare === 1 ? name : broken(name, w => fits(w, 0.85)), scale: 0.85, more: spare };
}

// How wide the columns are beside each other: wider where classes at the same time share one, and then narrower for other
// days without classes. 0 for a line.
function columnWidths(days) {
    const most = days.map(d => lanes(d.items).reduce((n, l) => Math.max(n, l.lanes), 1));
    const shared = most.some(n => n > 1);
    return days.map((d, i) => d.line ? 0 : most[i] > 2 ? 2 : most[i] === 2 ? 1.5 : shared && d.items.length === 0 && d.days_away !== 0 ? 0.8 : 1);
}

// The day of the first classes, when these days begin later than today and there are none before them; or null.
function firstClasses(schedule) {
    const n = schedule && schedule.from > 0 ? schedule.next : null;
    const days = n ? schedule.days : [];
    return n && days.some(d => d.date === n.date) ? n : null;
}

// The hours the week view needs, whole ones and at least four: { from, to }
function hours(days) {
    let from = 24, to = 0;
    for (const d of days)
        for (const i of d.items)
            if (!i.all_day) {
                from = Math.min(from, Math.floor(i.from_min / 60));
                to = Math.max(to, Math.ceil(i.to_min / 60));
            }
    if (from >= 24)
        return { from: 8, to: 16 };
    to = Math.max(to, from + 1);
    if (to - from < 4)
        to = Math.min(24, from + 4);
    return { from: Math.min(from, to - 4), to: to };
}

// The hours between classes that are free on all of these days, two or more in a row: [{ from, to }]
function freeHours(days) {
    const busy = [];
    for (const d of days)
        for (const i of d.items)
            if (!i.all_day) {
                const from = Math.floor(i.from_min / 60);
                for (let h = from; h < Math.max(from + 1, Math.ceil(i.to_min / 60)); h++)
                    busy[h] = true;
            }
    const free = [];
    let last = -1;
    for (let h = 0; h < busy.length; h++)
        if (busy[h]) {
            if (last >= 0 && h - last > 2)
                free.push({ from: last + 1, to: h });
            last = h;
        }
    return free;
}

// How far down a minute of the day is, when the hours in `bands` are only `band` high together.
function place(minute, from, bands, hour, band) {
    let y = (minute - from * 60) / 60 * hour;
    for (const b of bands) {
        const inside = Math.min(Math.max(minute / 60 - b.from, 0), b.to - b.from);
        y += inside * (band / (b.to - b.from) - hour);
    }
    return y;
}

// Classes at the same time go side by side: each gets its lane and how many there are.
function lanes(items) {
    const out = [];
    let group = [], ends = [], groupEnd = -1;
    const close = () => {
        for (const g of group)
            g.lanes = ends.length;
        group = [];
        ends = [];
    };
    for (const i of items.filter(i => !i.all_day).sort((a, b) => a.from_min - b.from_min || b.to_min - a.to_min)) {
        const end = Math.max(i.to_min, i.from_min + 15);
        if (i.from_min >= groupEnd)
            close();
        let lane = ends.findIndex(e => e <= i.from_min);
        if (lane < 0)
            lane = ends.length;
        ends[lane] = end;
        groupEnd = Math.max(groupEnd, end);
        const place = { item: i, lane: lane, lanes: 1 };
        group.push(place);
        out.push(place);
    }
    close();
    return out;
}

// The day, time and room of a hidden class. No i18n in this file, so the words come from outside.
function hiddenWhen(h, allDay, year) {
    return [h.weekday + " " + longDate(h.date, year), h.all_day ? allDay : h.start + "–" + h.end, h.room].filter(s => s !== "").join(" · ");
}

// Hides Plasma's hover box at once. By itself it stays for 0.2 s after a click and covers the pop-up.
// The box belongs to an item around the widget, in the panel or in the tray.
function hideHoverBox(item) {
    for (let p = item.parent; p; p = p.parent)
        if (typeof p.hideImmediately === "function")
            p.hideImmediately();
}

// How many icons the system tray around the widget keeps in its drawer. Its pop-up has the
// arrow at the top left only when there are some.
function trayHidden(item) {
    for (let p = item.parent; p; p = p.parent)
        if (p.hiddenLayout && p.hiddenLayout.itemCount !== undefined)
            return p.hiddenLayout.itemCount;
    return 0;
}
