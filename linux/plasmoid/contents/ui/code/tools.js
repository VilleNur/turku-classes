.pragma library

// Quotes one argument for /bin/sh.
function shq(s) {
    return "'" + String(s).replace(/'/g, "'\\''") + "'";
}

// Shell command for the helper. ~/.local/bin comes first because Plasma's
// own PATH often lacks it.
function command(program, args) {
    const prog = (program || "").trim() || "todayclasses";
    const quoted = prog.startsWith("~/") ? '"$HOME"/' + shq(prog.slice(2)) : shq(prog);
    return 'PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH" ' + quoted + " " + args.map(shq).join(" ");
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
        return { error: "The todayclasses program was not found. Run install.sh, or set its path in the Timetable settings." };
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

// "19:23" today, "25.12. 19:23" on another day
function when(ts) {
    const d = new Date(ts * 1000);
    const today = d.toDateString() === new Date().toDateString();
    return (today ? "" : pad(d.getDate()) + "." + pad(d.getMonth() + 1) + ". ") + clock(ts);
}

// "in 25 min", "in 2 h 05 min"
function relative(secs) {
    const m = Math.max(0, Math.ceil(secs / 60));
    if (m < 1) return "now";
    if (m < 60) return "in " + m + " min";
    return "in " + Math.floor(m / 60) + " h " + pad(m % 60) + " min";
}

// Short badge text: "25m", "3h"
function badge(secs) {
    const m = Math.max(0, Math.ceil(secs / 60));
    if (m < 60) return m + "m";
    return Math.round(m / 60) + "h";
}

// "11.01.2027"
function date(ts) {
    const d = new Date(ts * 1000);
    return pad(d.getDate()) + "." + pad(d.getMonth() + 1) + "." + d.getFullYear();
}

// "2027-01-15" -> "15.01."
function shortDate(iso) {
    const p = iso.split("-");
    return p[2] + "." + p[1] + ".";
}

// Plain text for a tooltip that also has colors.
function styled(s) {
    return String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/\n/g, "<br>");
}
