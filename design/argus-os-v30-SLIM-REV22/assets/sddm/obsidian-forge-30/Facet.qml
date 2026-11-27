import QtQuick 2.15
// Procedural smoked metal, drawn once per state/size (no tiled texture).
Canvas {
    id: surface
    property real bevel: 8
    property real materialOpacity: 1.0
    property url frostSource: ""
    property real sceneWidth: 0
    property real sceneHeight: 0
    property real sceneX: 0
    property real sceneY: 0
    property real imageWidth: 1920
    property real imageHeight: 1080
    onFrostSourceChanged: { if (frostSource.toString().length) loadImage(frostSource); requestPaint() }
    onImageLoaded: requestPaint()
    onSceneWidthChanged: requestPaint()
    onSceneHeightChanged: requestPaint()
    onSceneXChanged: requestPaint()
    onSceneYChanged: requestPaint()
    Component.onCompleted: { if (frostSource.toString().length) loadImage(frostSource) }
    onMaterialOpacityChanged: requestPaint()
    property color upper: "#242424"
    property color lower: "#101010"
    property color edge: "#747474"
    property bool luminous: false
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onBevelChanged: requestPaint()
    onUpperChanged: requestPaint()
    onLowerChanged: requestPaint()
    onEdgeChanged: requestPaint()
    onLuminousChanged: requestPaint()
    onPaint: {
        var ctx=getContext("2d"), w=width, h=height, c=Math.min(bevel,w/4,h/4);
        if(w<2 || h<2) return;
        ctx.clearRect(0,0,w,h);
        ctx.beginPath(); ctx.moveTo(c,.5);ctx.lineTo(w-c,.5);ctx.lineTo(w-.5,c);ctx.lineTo(w-.5,h-c);ctx.lineTo(w-c,h-.5);ctx.lineTo(c,h-.5);ctx.lineTo(.5,h-c);ctx.lineTo(.5,c);ctx.closePath();
        if(frostSource.toString().length && isImageLoaded(frostSource) && sceneWidth>0 && sceneHeight>0){
            var scale=Math.max(sceneWidth/imageWidth,sceneHeight/imageHeight);
            var bw=imageWidth*scale,bh=imageHeight*scale;
            ctx.save();ctx.clip();ctx.drawImage(frostSource,(sceneWidth-bw)/2-sceneX,(sceneHeight-bh)/2-sceneY,bw,bh);ctx.restore();
        }
        var material=ctx.createLinearGradient(0,0,0,h);
        material.addColorStop(0,upper);material.addColorStop(1,lower);
        ctx.fillStyle=material;ctx.globalAlpha=materialOpacity;ctx.fill();ctx.globalAlpha=1;
        if(frostSource.toString().length && sceneWidth>0){
            ctx.save();ctx.clip();var beam=ctx.createLinearGradient(w*.5,h*.15,w*.98,h*.75);
            beam.addColorStop(0,"rgba(255,255,255,0)");beam.addColorStop(.40,"rgba(255,255,255,0)");beam.addColorStop(.54,"rgba(255,255,255,0.06)");beam.addColorStop(.72,"rgba(255,255,255,0)");beam.addColorStop(1,"rgba(255,255,255,0)");ctx.fillStyle=beam;ctx.fillRect(0,0,w,h);ctx.restore();
        }
        if(luminous){
            ctx.save();ctx.clip();ctx.strokeStyle="rgba(255,105,0,0.12)";ctx.lineWidth=8;ctx.stroke();ctx.strokeStyle="rgba(255,145,35,0.30)";ctx.lineWidth=3;ctx.stroke();ctx.restore();
        }
        ctx.strokeStyle=edge;ctx.lineWidth=1;ctx.stroke();
    }
}
