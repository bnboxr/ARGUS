import QtQuick
import QtQuick.Layouts
import QtQml.Models
import QtQuick.Controls as Controls
import org.kde.plasma.plasmoid
import org.kde.taskmanager as TaskManager
import org.kde.plasma.plasma5support as Plasma5Support

PlasmoidItem {
    id: root
    preferredRepresentation: fullRepresentation
    // Only fixed local application names; no command supplied by user data.
    readonly property var buttons: [
        { label: "TERMINAL", command: "x-terminal-emulator --ember-layout" },
        { label: "FILES", command: "dolphin" },
        { label: "NETWORK", command: "systemsettings kcm_networkmanagement" },
        { label: "SYSTEM", command: "plasma-systemmonitor" },
        { label: "LABS", command: "kate" }
    ]
    property int activeSection: -1
    function sectionFor(appId) {
        var id = String(appId).toLowerCase().replace(/\.desktop$/, "")
        if (["obsidian-argus", "argus-glass", "org.kde.konsole"].indexOf(id) >= 0) return 0
        if (id === "org.kde.dolphin" || id === "dolphin") return 1
        if (id === "org.kde.plasma-systemmonitor" || id === "plasma-systemmonitor") return 3
        if (id === "org.kde.kate" || id === "kate") return 4
        // System Settings is shared by all KCMs: do not falsely mark Network.
        return -1
    }
    function syncActive() {
        var found = -1
        for (var i = 0; i < taskItems.count; ++i) {
            var item = taskItems.objectAt(i)
            if (item && item.active) { found = sectionFor(item.appId); break }
        }
        activeSection = found
    }
    TaskManager.TasksModel { id: tasks; groupMode: TaskManager.TasksModel.GroupDisabled }
    Instantiator {
        id: taskItems
        model: tasks
        delegate: QtObject {
            required property var model
            property bool active: model.IsActive
            property string appId: model.AppId
            onActiveChanged: Qt.callLater(root.syncActive)
            onAppIdChanged: Qt.callLater(root.syncActive)
        }
        onObjectAdded: Qt.callLater(root.syncActive)
        onObjectRemoved: Qt.callLater(root.syncActive)
    }
    property string statusMessage: "ARGUS application launcher"
    toolTipMainText: "ARGUS OS // EMBER"
    toolTipSubText: statusMessage
    Plasma5Support.DataSource {
        id: launch
        engine: "executable"
        connectedSources: []
        onNewData: function(sourceName, data) {
            disconnectSource(sourceName)
            if (Number(data["exit code"]) !== 0) root.statusMessage = "Application failed to start: " + sourceName
            else root.statusMessage = "Application exited: " + sourceName
        }
    }
    fullRepresentation: Item {
        Layout.minimumWidth: 425
        Layout.preferredWidth: 545
        Layout.minimumHeight: 25
        RowLayout {
            anchors.fill: parent
            anchors.leftMargin: 5
            anchors.rightMargin: 5
            spacing: 8
            // The existing Kickoff icon is the A mark; do not duplicate it.
            Text { text: "ARGUS OS //"; color: "#eeeeee"; font.family: "monospace"; font.pixelSize: 12; font.letterSpacing: 1.5 }
            Repeater {
                model: root.buttons
                delegate: Controls.Button {
                    id: button
                    required property var modelData
                    required property int index
                    Layout.fillHeight: true
                    Layout.fillWidth: true
                    text: modelData.label
                    hoverEnabled: true
                    padding: 3
                    onClicked: {
                        root.statusMessage = "Requested: " + modelData.label
                        launch.connectSource(modelData.command)
                    }
                    contentItem: Text {
                        text: button.text
                        font.family: "monospace"; font.pixelSize: 11; font.letterSpacing: .8
                        color: button.hovered || root.activeSection === button.index ? "#ff9837" : "#d7d7d7"
                        horizontalAlignment: Text.AlignHCenter; verticalAlignment: Text.AlignVCenter
                    }
                    background: Item {
                        Rectangle {
                            anchors.fill: parent; anchors.margins: 2
                            color: "#442006"; opacity: button.down ? .75 : button.hovered ? .38 : root.activeSection === button.index ? .24 : 0
                            Behavior on opacity { NumberAnimation { duration: 120 } }
                        }
                        Rectangle { anchors.bottom: parent.bottom; anchors.horizontalCenter: parent.horizontalCenter; width: parent.width * .8; height: 1; color: "#ff7900"; opacity: button.hovered || root.activeSection === button.index ? 1 : 0; Behavior on opacity { NumberAnimation { duration: 140 } } }
                    }
                }
            }
        }
    }
}
