import QtQuick
import org.kde.plasma.plasmoid
WallpaperItem {
    id: wallpaper
    VelvetBackground { anchors.fill: parent }
    // Separate optical outline; no second video decoder or input capture.
    Image { anchors.fill: parent; source: "ember-frame.png"; fillMode: Image.Stretch; smooth: true }
}
