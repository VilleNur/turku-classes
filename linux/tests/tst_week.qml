import QtTest
import "../plasmoid/contents/ui/code/tools.js" as Tools

// The week view's calculations: qmltestrunner -input linux/tests
TestCase {
    name: "Week"

    function item(from, to, allDay) {
        return { from_min: from * 60, to_min: to * 60, all_day: allDay === true };
    }
    function day(weekend, items) {
        return { weekend: weekend, items: items };
    }

    function test_dayAfter() {
        compare(Tools.dayAfter("2026-12-31", 11), "2027-01-11");
        compare(Tools.dayAfter("2027-03-27", 2), "2027-03-29");   // over the change to summer time
        compare(Tools.dayAfter("2027-01-31", 0), "2027-01-31");
    }
    function test_weekNumber() {
        const days = ["2026-12-31", "2027-01-01", "2027-01-03", "2027-01-04", "2027-01-11", "2026-01-01", "2025-12-28", "2025-12-29", "2021-01-03", "2024-12-30"];
        compare(days.map(Tools.weekNumber), [53, 53, 53, 1, 2, 1, 52, 1, 53, 1]);
        compare(["2027-01-03", "2027-01-04"].map(Tools.isMonday), [false, true]);
    }
    function test_hiddenWhen() {
        const h = { weekday: "Friday", date: "2027-01-15", start: "10:15", end: "12:00", all_day: false, room: "R1" };
        compare(Tools.hiddenWhen(h, "All day", 2026), "Friday 15.1.2027 · 10:15–12:00 · R1");
        compare(Tools.hiddenWhen(Object.assign({}, h, { all_day: true, room: "" }), "All day", 2027), "Friday 15.1. · All day");
    }

    function test_dates() {
        compare([Tools.shortDate("2027-01-05"), Tools.longDate("2027-01-05", 2027), Tools.longDate("2026-12-31", 2027)], ["5.1.", "5.1.", "31.12.2026"]);
        compare(Tools.date(new Date(2027, 0, 5, 12).getTime() / 1000, 2026), "5.1.2027");
        const now = new Date();
        compare(Tools.date(now.getTime() / 1000), now.getDate() + "." + (now.getMonth() + 1) + ".");
        compare(Tools.when(new Date(2025, 0, 5, 9, 3).getTime() / 1000), "5.1. 09:03");
    }

    // Never more time than there is.
    function test_badge() {
        compare([30, 59 * 60, 3600, 5400, 7199 - 60, 7200].map(Tools.badge), ["1m", "59m", "1h", "1h", "1h", "2h"]);
    }

    // The tray is found from any depth, and a panel or the desktop has none.
    function test_trayHidden() {
        const tray = { hiddenLayout: { itemCount: 3 }, parent: null };
        compare(Tools.trayHidden({ parent: { parent: tray } }), 3);
        compare(Tools.trayHidden({ parent: { parent: null } }), 0);
        compare(Tools.trayHidden({ parent: null }), 0);
    }

    // Every box around the widget, and nothing else.
    function test_hideHoverBox() {
        let hidden = 0;
        const box = parent => ({ parent: parent, hideImmediately: () => hidden++ });
        Tools.hideHoverBox({ parent: { parent: box({ parent: box(null) }) } });
        compare(hidden, 2);
        Tools.hideHoverBox({ parent: null });
        compare(hidden, 2);
    }

    function test_narrowName() {
        const shown = (s, room, lines, spare) => { const r = Tools.narrowName(s, lines, spare, (t, scale) => t.length * scale <= room); return [r.text.replace(/\u00ad/g, "~"), r.scale, r.more]; };
        compare(shown("Kemia", 6, 2, 1), ["Kemia", 1, 0]);
        compare(shown("Statistics", 8, 2, 1), ["Statis~tics", 1, 0]);
        compare(shown("Statistics", 6, 2, 1), ["Statis~tics", 0.85, 0]);   // smaller before the room is left out
        compare(shown("Linear Algebra", 8, 1, 1), ["Linear Algebra", 1, 1]);
        compare(shown("Statistics", 5, 2, 1), ["Sta~tis~tics", 1, 1]);
        compare(shown("Statistics", 5, 1, 0), ["Statistics", 0.85, 0]);   // one line, cut
        compare(shown("DTEK20420000", 9, 2, 0), ["DTEK20420000", 1, 0]);
    }
    function test_columnWidths() {
        const one = day(false, [item(10, 12), item(12, 14)]), two = day(false, [item(10, 12), item(11, 13)]), three = day(false, [item(10, 12), item(10, 12), item(10, 12)]);
        compare(Tools.columnWidths([one, day(false, [])]), [1, 1]);   // as before when nothing overlaps
        compare(Tools.columnWidths([one, two, three, day(false, []), Object.assign(day(false, []), { days_away: 0 })]), [1, 1.5, 2, 0.8, 1]);
        compare(Tools.columnWidths([two, Object.assign(day(true, []), { line: true })]), [1.5, 0]);
    }

    function test_weekends() {
        const days = [day(false, []), day(true, []), day(true, [item(10, 12)])];
        const seen = w => Tools.weekDays(days, w).map(d => d.line);
        compare(seen("line"), [false, true, false]);
        compare(seen("show"), [false, false, false]);
        compare(seen("hide"), [false, false]);   // the one with a class stays
        compare(Tools.weekDays(null, "line"), []);
        // No lines at the end, where nothing comes after them.
        compare(Tools.weekDays(days.slice(0, 2).concat([day(true, [])]), "line").length, 1);
        compare(Tools.weekDays(days.slice(0, 2), "show").length, 2);
        compare(Tools.weekDays([day(true, [])], "line"), []);
    }

    // `room` in letters, all of them as wide.
    function test_wholeWords() {
        const shown = (s, room) => { const r = Tools.wholeWords(s, (t, scale) => t.length * scale <= room); return [r.text.replace(/\u00ad/g, "~").replace(/\u200b/g, "_"), r.scale]; };
        compare(shown("Linear Algebra", 7), ["Linear Algebra", 1]);
        compare(shown("Tilastotiede", 11.5), ["Tilastotiede", 0.95]);
        compare(shown("Tilastotiede", 11), ["Tilasto~tiede", 1]);
        compare(shown("Tutkimusmenetelmät, kevät", 14), ["Tutkimus~menetelmät, kevät", 1]);
        compare(shown("Yhteiskuntatieteellinen", 9), ["Yhteis~kuntatie~teellinen", 1]);
        compare(shown("Kemia-seminaarityö", 12), ["Kemia-_seminaarityö", 1]);
        compare(shown("DTEK20420000", 5), ["DTEK20420000", 1]);   // a code stays as it is
        compare(shown("Kemia", 0), ["Kemia", 1]);   // before it has a width
    }

    function test_firstClasses() {
        const days = ["2027-01-11", "2027-01-12"].map(d => ({ date: d }));
        const first = (from, date) => { const n = Tools.firstClasses({ from: from, days: days, next: date ? { date: date } : null }); return n ? n.date : null; };
        compare(first(11, "2027-01-11"), "2027-01-11");
        compare(first(10, "2027-01-12"), "2027-01-12");
        compare(first(0, "2027-01-11"), null);   // from today: nothing to explain
        compare(first(11, "2027-01-04"), null);  // there are classes before these days
        compare(first(11, null), null);
        compare(Tools.firstClasses(null), null);
    }

    function test_hours() {
        const h = (...items) => { const r = Tools.hours([day(false, items)]); return [r.from, r.to]; };
        compare(h(item(8.25, 10), item(14, 15.75)), [8, 16]);
        compare(h(item(12, 13)), [12, 16]);
        compare(h(item(22, 24)), [20, 24]);
        compare(h(item(0, 24, true)), [8, 16]);   // only an all-day class
        compare(h(item(0, 24)), [0, 24]);
        compare(h(item(23, 23)), [20, 24]);
    }

    function test_freeHours() {
        const f = (...days) => Tools.freeHours(days.map(items => day(false, items))).map(b => [b.from, b.to]);
        compare(f([item(10.25, 12)], [item(8.25, 9.75), item(14.25, 16)]), [[12, 14]]);
        compare(f([item(8, 12)], [item(14, 16)], [item(12.5, 13)]), []);         // one day has a class there
        compare(f([item(8, 12.25), item(14, 16)]), []);                          // one hour is not enough
        compare(f([item(8, 9), item(11, 12), item(15, 16)]), [[9, 11], [12, 15]]);
        compare(f([item(9, 9), item(12, 13), item(0, 24, true)]), [[10, 12]]);   // without a length; all day
        compare(f([item(12, 13)]), []);                                          // nothing before or after the classes
        compare(f([]), []);
    }

    function test_place() {
        const y = (hour, bands) => Tools.place(hour * 60, 8, bands, 40, 20);
        compare([8, 10.5, 16].map(h => y(h, [])), [0, 100, 320]);
        const bands = [{ from: 12, to: 14 }];
        compare([12, 13, 14, 16].map(h => y(h, bands)), [160, 170, 180, 260]);   // 13 is in the middle of the band
        compare(y(17, bands.concat({ from: 15, to: 17 })), 240);
    }

    function test_lanes() {
        const l = (...items) => Tools.lanes(items).map(p => [p.lane, p.lanes]);
        compare(l(item(8, 10), item(10, 12)), [[0, 1], [0, 1]]);
        compare(l(item(8, 10), item(9, 11), item(10, 12), item(13, 14)), [[0, 2], [1, 2], [0, 2], [0, 1]]);
        compare(l(item(8, 9), item(8, 12), item(8, 10)), [[0, 3], [1, 3], [2, 3]]);
        compare(l(item(9, 9), item(9, 9)), [[0, 2], [1, 2]]);   // without a length
        compare(l(item(0, 24, true)), []);
    }
}
