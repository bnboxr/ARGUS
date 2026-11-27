import QtQuick
import QtQuick.Controls.Basic
import QtQuick.Layouts

Item {
    id: root
    width: 1920; height: 1080
    property bool failed: false
    property bool working: false
    property bool previewOnly: typeof sddm === "undefined"
    property real density: Math.max(.76, Math.min(1.15, Math.min(width/1366,height/768)))
    property color silver: "#dddddd"
    // Explicit local palette: never inherit a distribution accent.
    palette.window: "#090909"
    palette.windowText: "#dddddd"
    palette.base: "#101010"
    palette.alternateBase: "#181818"
    palette.text: "#dddddd"
    palette.button: "#202020"
    palette.buttonText: "#dddddd"
    palette.highlight: "#823800"
    palette.highlightedText: "#eeeeee"
    palette.link: "#ff912d"
    palette.linkVisited: "#999999"
    palette.accent: "#ff7900"
    VelvetBackground { anchors.fill: parent }
    Image { anchors.left:parent.left; anchors.right:parent.right; anchors.bottom:parent.bottom; height:Math.min(root.height*.17,150); source:"ember-wave.png"; fillMode:Image.Stretch; opacity:.8 }
    Item {
        id: card
        width:Math.min(root.width-40,458*root.density)
        height:Math.min(root.height-64,486*root.density)
        anchors.centerIn:parent
        opacity: 0
        NumberAnimation on opacity { from: 0; to: 1; duration: 260; easing.type: Easing.OutCubic }
        Facet { anchors.fill:parent; bevel:18; materialOpacity:.55; sceneWidth:root.width; sceneHeight:root.height; sceneX:card.x; sceneY:card.y; imageWidth:1920; imageHeight:1080; upper:"#090909"; lower:"#060606"; edge:"#a64b0a"; luminous:false }
        OrbitEdge { anchors.fill: parent; bevel:18 }
        ColumnLayout {
            anchors.fill:parent; anchors.margins:26*root.density; spacing:7*root.density
            Item {
                Layout.fillWidth:true; Layout.preferredHeight:86*root.density
                Column {
                    anchors.centerIn:parent; spacing:5*root.density
                    Image { anchors.horizontalCenter:parent.horizontalCenter; source:"argus-a.svg"; width:60*root.density; height:width; fillMode:Image.PreserveAspectFit }
                    Image { anchors.horizontalCenter:parent.horizontalCenter; source:"argus-wordmark.svg"; width:120*root.density; height:16*root.density; fillMode:Image.PreserveAspectFit }
                }
            }
            Text { Layout.alignment:Qt.AlignHCenter; text:"Sign in"; color:"#eeeeee"; font.pixelSize:19*root.density; font.weight:Font.DemiBold; font.letterSpacing:.4 }
            Text { Layout.alignment:Qt.AlignHCenter; text:"Secure desktop session"; color:"#9d9d9d"; font.pixelSize:11*root.density }
            Item { Layout.preferredHeight:3*root.density }
            Text { text:"USER"; color:"#aaaaaa"; font.pixelSize:10*root.density; font.letterSpacing:1.1 }
            TextField {
                id: user; Layout.fillWidth:true; Layout.preferredHeight:35*root.density
                color:root.silver; placeholderText:"Username"; placeholderTextColor:"#858585"; selectByMouse:true; leftPadding:12; rightPadding:12
                font.pixelSize:13*root.density; selectionColor:"#823800"; selectedTextColor:"#fff2df"
                text: typeof userModel !== "undefined" ? (userModel.lastUser || "") : ""
                background:Facet { bevel:6; materialOpacity:.92; upper:"#15100c"; lower:"#090909"; edge:user.activeFocus?"#ff962d":"#794015"; luminous:user.activeFocus }
                onAccepted: secret.forceActiveFocus()
            }
            Text { text:"PASSWORD"; color:"#aaaaaa"; font.pixelSize:10*root.density; font.letterSpacing:1.1 }
            TextField {
                id: secret; Layout.fillWidth:true; Layout.preferredHeight:35*root.density
                color:root.silver; placeholderText:"Password"; placeholderTextColor:"#858585"; leftPadding:12; rightPadding:12
                font.pixelSize:13*root.density; echoMode:TextInput.Password; selectionColor:"#823800"; selectedTextColor:"#fff2df"
                background:Facet { bevel:6; materialOpacity:.92; upper:"#15100c"; lower:"#090909"; edge:secret.activeFocus?"#ff962d":"#794015"; luminous:secret.activeFocus }
                onAccepted:root.authenticate()
            }
            ComboBox {
                id: sessions; Layout.fillWidth:true; Layout.preferredHeight:36*root.density
                model:typeof sessionModel!=="undefined"?sessionModel:["Plasma (Wayland)"]
                textRole:typeof sessionModel!=="undefined"?"name":""; currentIndex:typeof sessionModel!=="undefined"?Math.max(0,sessionModel.lastIndex):0
                font.pixelSize:12*root.density
                contentItem:Text { text:sessions.displayText; color:"#cccccc"; verticalAlignment:Text.AlignVCenter; leftPadding:12; font.pixelSize:12*root.density }
                indicator:Canvas { x:sessions.width-25; y:(sessions.height-height)/2; width:12;height:12; onPaint:{var c=getContext("2d");c.clearRect(0,0,12,12);c.strokeStyle="#bcbcbc";c.lineWidth=1.2;c.beginPath();c.moveTo(2,4);c.lineTo(6,8);c.lineTo(10,4);c.stroke();} }
                background:Facet { bevel:6; materialOpacity:.92; upper:"#151515"; lower:"#0f0f0f"; edge:sessions.activeFocus?"#ff962d":"#794015" }
                delegate:ItemDelegate { id: sessionDelegate; width:sessions.width; text:typeof sessionModel!=="undefined" ? model.name : modelData; highlighted:sessions.highlightedIndex===index; contentItem:Text { text:sessionDelegate.text; color:"#dddddd"; verticalAlignment:Text.AlignVCenter; font.pixelSize:12*root.density }
                background:Rectangle { color:sessionDelegate.highlighted?"#303030":"#121212" } }
                popup:Popup { y:sessions.height+2; width:sessions.width; implicitHeight:Math.min(contentItem.implicitHeight,240); padding:1; contentItem:ListView { clip:true; implicitHeight:contentHeight; model:sessions.popup.visible?sessions.delegateModel:null; currentIndex:sessions.highlightedIndex }
                background:Facet { bevel:5; upper:"#1c1c1c"; lower:"#0f0f0f"; edge:"#666666" } }
            }
            Text { Layout.fillWidth:true; horizontalAlignment:Text.AlignHCenter; font.pixelSize:11*root.density; color:root.failed?"#eeeeee":"#9e9e9e"; text:root.failed?"Authentication failed. Try again.":root.working?"Signing in…":" " }
            Button {
                id: submit; Layout.fillWidth:true; Layout.preferredHeight:41*root.density; enabled:!root.working; text:"Sign in   ›"
                contentItem:Text { text:submit.text; color:"#eeeeee"; horizontalAlignment:Text.AlignHCenter; verticalAlignment:Text.AlignVCenter; font.pixelSize:12*root.density; font.letterSpacing:.7 }
                background:Facet { bevel:7; materialOpacity:submit.down ? .98 : (submit.hovered ? .94 : .88); upper:"#301505"; lower:submit.down?"#572200":submit.hovered?"#402006":"#120b06"; edge:submit.hovered||submit.activeFocus?"#ff9d44":"#ac4e08"; luminous:false }
                onClicked:root.authenticate()
            }
            Item { Layout.fillHeight:true }
            RowLayout {
                Layout.alignment:Qt.AlignHCenter; spacing:18*root.density
                Button { id: restart; text:"Restart"; flat:true; enabled:!root.previewOnly && sddm.canReboot; implicitWidth:100*root.density; implicitHeight:29*root.density; contentItem:Text { text:restart.text; color:restart.enabled?"#bdbdbd":"#666666"; horizontalAlignment:Text.AlignHCenter; verticalAlignment:Text.AlignVCenter; font.pixelSize:11*root.density }
                background:Facet { bevel:5; materialOpacity:restart.hovered ? .85 : .35; upper:restart.hovered?"#252525":"#111111"; lower:"#0b0b0b"; edge:"#464646" }
                onClicked:if(!root.previewOnly)sddm.reboot() }
                Button { id: power; text:"Power off"; flat:true; enabled:!root.previewOnly && sddm.canPowerOff; implicitWidth:100*root.density; implicitHeight:29*root.density; contentItem:Text { text:power.text; color:power.enabled?"#bdbdbd":"#666666"; horizontalAlignment:Text.AlignHCenter; verticalAlignment:Text.AlignVCenter; font.pixelSize:11*root.density }
                background:Facet { bevel:5; materialOpacity:power.hovered ? .85 : .35; upper:power.hovered?"#252525":"#111111"; lower:"#0b0b0b"; edge:"#464646" }
                onClicked:if(!root.previewOnly)sddm.powerOff() }
            }
        }
    }
    Connections { target:root.previewOnly?null:sddm; function onLoginFailed(){root.working=false;root.failed=true;secret.clear();secret.forceActiveFocus()} }
    function authenticate(){if(root.previewOnly||root.working||!user.text.trim().length)return;root.working=true;root.failed=false;sddm.login(user.text.trim(),secret.text,sessions.currentIndex)}
    Component.onCompleted: { if(user.text.length)secret.forceActiveFocus();else user.forceActiveFocus() }
}
