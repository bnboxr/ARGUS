import QtQuick
Item {
    id: root
    property bool motionEnabled: true
    Rectangle { anchors.fill: parent; color: "#050505" }
    Image { anchors.fill: parent; source: Qt.resolvedUrl("background.png"); fillMode: Image.PreserveAspectCrop; asynchronous: true }
    Loader { anchors.fill: parent; active: root.motionEnabled && root.visible; asynchronous: true; source: "VelvetVideo.qml" }
}
