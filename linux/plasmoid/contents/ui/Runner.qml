import QtCore
import QtQuick
import org.kde.plasma.plasma5support as P5Support
import "code/tools.js" as Tools

// Runs the todayclasses program without blocking Plasma.
P5Support.DataSource {
    id: runner

    property string program
    property int count: 0
    property var callbacks: ({})

    engine: "executable"
    connectedSources: []
    onNewData: (source, data) => {
        const cb = callbacks[source];
        delete callbacks[source];
        disconnectSource(source);
        if (cb)
            cb(data["exit code"], data["stdout"], data["stderr"]);
    }

    function start(command, cb) {
        // Plasma takes the same command for the same run, so each gets a number.
        count += 1;
        const source = "TODAYCLASSES_RUN=" + count + "; " + command;
        callbacks[source] = cb;
        connectSource(source);
    }

    function run(args, cb) {
        start(Tools.command(program, args), cb);
    }

    // For a calendar link, which is like a password: every program can see the command line of
    // the others. So the link goes through a file that only the user can open, in the folder for
    // such files (it is in memory). The program deletes it, and otherwise the shell does.
    function runWithLink(args, link, cb) {
        const folder = String(StandardPaths.writableLocation(StandardPaths.RuntimeLocation));
        if (folder === "") {
            cb(1, "", i18n("There is no private folder for passing on the link. Add it in a terminal: todayclasses set-url"));
            return;
        }
        const file = folder + "/todayclasses-" + Date.now() + "-" + Math.floor(Math.random() * 1e9);
        const settings = linkFile.createObject(runner, { location: file });
        settings.setValue("link", Tools.hex(link));
        settings.sync();
        settings.destroy();
        const path = decodeURIComponent(file.replace(/^file:\/\//, ""));
        const quoted = Tools.shq(path);
        // Qt lets others read the file, though not open the folder; the program insists on both.
        start("chmod 600 " + quoted + "; " + Tools.command(program, args.concat("--link-file", path)) + "; code=$?; rm -f " + quoted + "; exit $code", cb);
    }

    readonly property Component linkFile: Component { Settings {} }
}
