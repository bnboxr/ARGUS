import QtQuick
Canvas {
    id: edge
    property real bevel: 18
    property bool motionEnabled: true
    property real phase: 0.125
    property real strength: 1.0
    enabled: false
    // Small panel only. Time-based motion, no dependence on frame count.
    Timer { interval: 33; repeat: true; running: edge.visible && edge.motionEnabled; onTriggered: { edge.phase = (Date.now() % 9000) / 9000 } }
    onVisibleChanged: if (visible) requestPaint()
    onWidthChanged: requestPaint()
    onHeightChanged: requestPaint()
    onPhaseChanged: requestPaint()
    onBevelChanged: requestPaint()
    onStrengthChanged: requestPaint()
    onPaint: {
        if (width < 8 || height < 8) return;
        var ctx=getContext("2d"), w=width, h=height, c=Math.min(bevel,w/4,h/4);
        ctx.clearRect(0,0,w,h);
        var pts=[[c,.5],[w-c,.5],[w-.5,c],[w-.5,h-c],[w-c,h-.5],[c,h-.5],[.5,h-c],[.5,c]];
        ctx.save(); ctx.lineCap="round"; ctx.lineJoin="round"; ctx.beginPath();ctx.moveTo(pts[0][0],pts[0][1]);
        for(var j=1;j<8;j++)ctx.lineTo(pts[j][0],pts[j][1]);ctx.closePath();ctx.clip();
        // Angle travels continuously around the polygon. The polygon itself never rotates.
        for(var k=0;k<8;k++) {
            var a=pts[k], b=pts[(k+1)%8], dx=b[0]-a[0],dy=b[1]-a[1];
            var n=Math.max(1,Math.ceil(Math.sqrt(dx*dx+dy*dy)/6));
            for(var i=0;i<n;i++) {
                var f=(i+.5)/n, x=a[0]+dx*f,y=a[1]+dy*f;
                var angle=Math.atan2(y-h/2,x-w/2)/(2*Math.PI)+.25;
                var d=Math.abs(((angle-edge.phase)%0.5+0.75)%0.5-0.25);
                var glow=Math.exp(-d*d/.0019)*edge.strength;
                if(glow<.012)continue;
                for(var l=0;l<4;l++) {
                    ctx.lineWidth=[22,8,2,.85][l];ctx.strokeStyle=(l===3?"rgba(255,239,197,":l===2?"rgba(255,177,70,":"rgba(255,90,0,")+Math.min(1,glow*[.16,.42,.92,1.0][l]*(l===3?Math.exp(-d*d/.00012):1))+")";
                    ctx.beginPath();ctx.moveTo(a[0]+dx*i/n,a[1]+dy*i/n);ctx.lineTo(a[0]+dx*(i+1)/n,a[1]+dy*(i+1)/n);ctx.stroke();
                }
            }
        }
        ctx.restore();
    }
}
