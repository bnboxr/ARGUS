import QtQuick
import QtMultimedia
Item {
    id: root
    property bool ready: false
    property bool failed: false
    VideoOutput { id: output; anchors.fill: parent; fillMode: VideoOutput.PreserveAspectCrop; endOfStreamPolicy: VideoOutput.KeepLastFrame; opacity: root.ready && !root.failed ? 1 : 0 }
    MediaPlayer {
        id: player
        source: Qt.resolvedUrl("velvet.mp4")
        videoOutput: output
        loops: MediaPlayer.Infinite
        onErrorOccurred: function(error, errorString) { root.failed = true; console.warn("ARGUS Velvet: " + errorString); stop() }
        onPlaybackStateChanged: if (playbackState === MediaPlayer.PlayingState) root.ready = true
    }
    function sync() { if (visible && !failed) player.play(); else player.pause() }
    onVisibleChanged: sync()
    Component.onCompleted: sync()
}
