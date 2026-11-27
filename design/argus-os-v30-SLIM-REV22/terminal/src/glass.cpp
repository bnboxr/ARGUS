#include "glass.h"
#include "argus_brand.h"
#include <QPainter>
#include <QTimer>
#include <QRandomGenerator>
#include <QLinearGradient>
#include <QConicalGradient>
#include <QRadialGradient>
#include <QRegion>
#include <QTransform>
#include <QFont>
#include <QPaintEvent>
#include <QMouseEvent>
#include <QPolygonF>
#include <cmath>

QPainterPath cutPath(const QRectF &r, qreal c) {
    c=qBound(qreal(0),c,qMin(r.width(),r.height())/2);
    QPainterPath p;
    p.moveTo(r.left()+c,r.top()); p.lineTo(r.right()-c,r.top());
    p.lineTo(r.right(),r.top()+c); p.lineTo(r.right(),r.bottom()-c);
    p.lineTo(r.right()-c,r.bottom()); p.lineTo(r.left()+c,r.bottom());
    p.lineTo(r.left(),r.bottom()-c); p.lineTo(r.left(),r.top()+c);
    p.closeSubpath(); return p;
}

// Keep every element unfilled at rest: the sheet beneath is the only backdrop.
GlassButton::GlassButton(Kind k,const QString &label,QWidget *parent)
    : QAbstractButton(parent),kind(k) {
    setText(label); setCursor(Qt::PointingHandCursor);
    setFocusPolicy(Qt::StrongFocus); setAttribute(Qt::WA_Hover);
    setAutoFillBackground(false);
    if(kind==Tab||kind==Workspace) setCheckable(true);
    setAccessibleName(label);
    hoverFade.setDuration(120);hoverFade.setEasingCurve(QEasingCurve::OutCubic);
    connect(&hoverFade,&QVariantAnimation::valueChanged,this,[this](const QVariant &v){hoverProgress=v.toReal();update();});
}
void GlassButton::enterEvent(QEnterEvent *e){QAbstractButton::enterEvent(e);hoverFade.stop();hoverFade.setStartValue(hoverProgress);hoverFade.setEndValue(1.);hoverFade.start();}
void GlassButton::leaveEvent(QEvent *e){QAbstractButton::leaveEvent(e);hoverFade.stop();hoverFade.setStartValue(hoverProgress);hoverFade.setEndValue(0.);hoverFade.start();}
QSize GlassButton::sizeHint() const {
    if(kind==Tab) return {text().size()>6?148:116,34};
    return {(kind==Plus||kind==Workspace)?34:28,(kind==Plus||kind==Workspace)?34:30};
}
void GlassButton::setRestored(bool restored) {restoreIcon=restored;update();}
bool GlassButton::hitButton(const QPoint &p) const {
    return kind==Tab||kind==Plus||kind==Workspace?cutPath(QRectF(rect()).adjusted(.5,.5,-.5,-.5),7).contains(p):rect().contains(p);
}
void GlassButton::mousePressEvent(QMouseEvent *e){
    if(kind==Tab&&closeAction&&(e->button()==Qt::MiddleButton||(e->button()==Qt::LeftButton&&e->position().x()>=width()-23))){closingTab=true;e->accept();return;}QAbstractButton::mousePressEvent(e);
}
void GlassButton::mouseReleaseEvent(QMouseEvent *e){
    if(closingTab){closingTab=false;e->accept();if(rect().contains(e->position().toPoint())&&(e->button()==Qt::MiddleButton||(e->button()==Qt::LeftButton&&e->position().x()>=width()-23))){auto action=closeAction;if(action)action();}return;}QAbstractButton::mouseReleaseEvent(e);
}
void GlassButton::paintEvent(QPaintEvent *) {
    QPainter p(this); p.setRenderHint(QPainter::Antialiasing);
    const QRectF r=QRectF(rect()).adjusted(.5,.5,-.5,-.5);
    const bool active=isChecked(), hover=underMouse()||isDown();
    if(kind==Tab||kind==Plus||kind==Workspace) {
        auto path=cutPath(r,7);
        if(active||isDown()||hoverProgress>0.) p.fillPath(path,QColor(255,104,0,active?30:isDown()?25:qRound(14*hoverProgress)));
        p.setBrush(Qt::NoBrush);
        p.setPen(QPen(QColor(255,116,0,active?230:isDown()?195:80+qRound(115*hoverProgress)),1));
        p.drawPath(path);
        if(hasFocus() && !active) {
            p.setPen(QPen(QColor(215,215,215,105),1,Qt::DashLine));
            p.drawPath(cutPath(r.adjusted(2,2,-2,-2),5));
        }
    } else if(hoverProgress>0.||isDown()||hasFocus()) {
        p.fillPath(cutPath(r.adjusted(2,3,-2,-3),4),QColor(255,255,255,isDown()?22:hasFocus()?11:qRound(11*hoverProgress)));
    }
    const qreal x=r.center().x(),y=r.center().y();
    const QColor ink(232,232,232,active||hover||(kind!=Tab&&kind!=Workspace)?245:140);
    p.setPen(QPen(ink,1.15,Qt::SolidLine,Qt::RoundCap));
    switch(kind) {
    case Tab: {
        if(active){QLinearGradient hot(0,r.top(),0,r.bottom());hot.setColorAt(0,QColor(255,116,0,85));hot.setColorAt(.8,QColor(255,100,0,8));p.fillPath(cutPath(r,7),hot);p.setPen(QPen(QColor(255,165,64,235),1));p.drawLine(QPointF(8,1),QPointF(width()-8,1));}
        p.setPen(QPen(active?QColor(255,172,76):ink,1.4));p.drawLine(10,y-4,15,y);p.drawLine(15,y,10,y+4);p.drawLine(18,y+5,24,y+5);
        QFont f("monospace");f.setPixelSize(13);f.setLetterSpacing(QFont::AbsoluteSpacing,1.1);f.setBold(active);p.setFont(f);p.setPen(active?QColor(255,233,213):ink);p.drawText(QRectF(30,0,width()-53,height()),Qt::AlignVCenter|Qt::AlignLeft,text());
        p.setPen(QPen(active?QColor(255,129,24):QColor(140,140,140),1));p.drawLine(width()-17,y-3,width()-11,y+3);p.drawLine(width()-11,y-3,width()-17,y+3);break;
    }
    case Plus: p.drawLine(QPointF(x-5,y),QPointF(x+5,y));p.drawLine(QPointF(x,y-5),QPointF(x,y+5));break;
    case Workspace:
        p.setBrush(Qt::NoBrush);
        for(int row=0;row<2;++row)for(int col=0;col<2;++col)
            p.drawPath(cutPath(QRectF(x-7+col*8,y-7+row*8,6,6),1.5));
        break;
    case Minimize: p.drawLine(QPointF(x-4,y+2),QPointF(x+4,y+2));break;
    case Maximize:
        p.setBrush(Qt::NoBrush);
        if(restoreIcon) {
            QPolygonF back; back<<QPointF(x-2,y-4)<<QPointF(x+4,y-4)<<QPointF(x+4,y+2);p.drawPolyline(back);
            p.drawRect(QRectF(x-4,y-2,6,6));
        } else p.drawRect(QRectF(x-4,y-4,8,8));
        break;
    case Close: p.drawLine(QPointF(x-4,y-4),QPointF(x+4,y+4));p.drawLine(QPointF(x+4,y-4),QPointF(x-4,y+4));break;
    }
}
void ControlCapsule::paintEvent(QPaintEvent *) {
    QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.setBrush(Qt::NoBrush);
    p.setPen(QPen(QColor(205,91,12,150),1));
    p.drawPath(cutPath(QRectF(rect()).adjusted(.5,.5,-.5,-.5),7));
}
GlassSurface::GlassSurface(QWidget *parent):QWidget(parent) {
    setAttribute(Qt::WA_TransparentForMouseEvents);
    setAttribute(Qt::WA_NoSystemBackground);
    setAutoFillBackground(false);
    QRandomGenerator rng(0xA2675u);
    // Small, localized traces rather than a repeated field of diagonal stripes.
    for(int i=0;i<45;++i) {
        const bool right=i<28;
        const qreal x=(right?.86:.10)+(rng.generateDouble()-.5)*.11;
        const qreal y=(right?.62:.78)+(rng.generateDouble()-.5)*.16;
        const qreal len=.002+std::pow(rng.generateDouble(),2)*.025;
        const qreal slope=.6+rng.generateDouble()*.9;
        scratches.append(QLineF(x,y,x+len,y-len*slope));
    }
    clock.start();
    timer=new QTimer(this);timer->setInterval(17);
    connect(timer,&QTimer::timeout,this,[this]{if(motion&&isVisible()&&!window()->isMinimized()&&(animateInactive||window()->isActiveWindow())){
        // Repaint only the perimeter; the terminal content and material stay unchanged.
        QRegion ring(rect()); ring-=QRegion(rect().adjusted(45,45,-45,-45)); update(ring);
    }});
    timer->start();
}
void GlassSurface::setMotion(bool enabled){motion=enabled;update();}
void GlassSurface::configure(int c,int b,int sec,int g,int fps,bool inactive){animateInactive=inactive;corner=c;border=b;seconds=sec;glow=g;timer->setInterval(qRound(1000.0/fps));update();}
void GlassSurface::paintEvent(QPaintEvent *) {
    QPainter p(this);p.setRenderHint(QPainter::Antialiasing);
    const QRectF r=sheetRect(rect());
    if(r.width()<100||r.height()<100)return;
    const auto shape=cutPath(r,corner);
    const qreal w=r.width(),h=r.height();
    const qreal t=motion&&(animateInactive||window()->isActiveWindow())?clock.elapsed()/1000.0:0.;
    const qreal shift=0.;
    // Only optical accents here. No second dark fill, no inner plate.
    p.save();p.setClipPath(shape);
    QLinearGradient beam(r.left()+w*(.50+shift),r.top()+h*.15,
                         r.left()+w*(.98+shift),r.top()+h*.75);
    beam.setColorAt(0,QColor(255,255,255,0));
    beam.setColorAt(.40,QColor(255,255,255,0));
    beam.setColorAt(.49,QColor(255,255,255,7));
    beam.setColorAt(.54,QColor(255,255,255,15));
    beam.setColorAt(.60,QColor(255,255,255,6));
    beam.setColorAt(.72,QColor(255,255,255,0));
    beam.setColorAt(1,QColor(255,255,255,0));
    p.fillPath(shape,beam);
    for(int i=0;i<scratches.size();++i){
        const auto l=scratches.at(i);
        const QPointF a(r.left()+l.x1()*w,r.top()+l.y1()*h),b(r.left()+l.x2()*w,r.top()+l.y2()*h);
        QLinearGradient g(a,b);g.setColorAt(0,QColor(255,255,255,0));g.setColorAt(.48,QColor(255,255,255,8+i%12));g.setColorAt(1,QColor(255,255,255,0));
        p.setPen(QPen(g,.45));p.drawLine(a,b);
    }
    p.restore();
    // Single 1 px perimeter. Highlights are part of this stroke, not stacked rims.
    QLinearGradient edge(r.topLeft(),r.bottomRight());
    edge.setColorAt(0,QColor(255,121,14,215));
    edge.setColorAt(.22,QColor(184,69,8,95));
    edge.setColorAt(.43,QColor(233,94,10,175));
    edge.setColorAt(.66,QColor(157,58,6,80));
    edge.setColorAt(.85,QColor(255,110,0,180));
    edge.setColorAt(1,QColor(255,158,54,225));
    p.setBrush(Qt::NoBrush);p.setPen(QPen(edge,border/10.));p.drawPath(shape);
    // Two opposing soft silver arcs orbit the unchanged BOXCUT perimeter.
    paintOrbit(p,shape,r,t/seconds,glow/100.*(window()->isActiveWindow()?1.:.38));
    // Three slim engravings near the lower right, inside the sheet.
    p.setPen(QPen(QColor(225,225,225,115),.8));
    for(int i=0;i<3;++i){qreal x=r.right()-52+i*10,y=r.bottom()-6;p.drawLine(QPointF(x,y),QPointF(x+7,y-5));}
}

void paintOrbit(QPainter &p,const QPainterPath &path,const QRectF &r,qreal phase,qreal strength) {
    if(r.width()<8||r.height()<8)return;
    QConicalGradient g(r.center(),90.0-phase*360.0);
    const qreal stops[]={0.,.032,.075,.15,.25,.35,.425,.468,.5,.532,.575,.65,.75,.85,.925,.968,1.};
    const int alphas[]={255,190,68,8,0,8,68,190,255,190,68,8,0,8,68,190,255};
    p.save();p.setBrush(Qt::NoBrush);p.setClipPath(path,Qt::IntersectClip);
    for(int layer=0;layer<3;++layer){
        const qreal gain=layer==0?.48:layer==1?.86:1.0;
        for(int i=0;i<17;++i)g.setColorAt(stops[i],QColor(255,layer==2?218:90,layer==2?162:0,qBound(0,qRound(alphas[i]*gain*strength),255)));
        p.setPen(QPen(QBrush(g),layer==0?34.:layer==1?10.:1.8,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));p.drawPath(path);
    }
    // Two hot cores follow the same angle as the rotating gradient and intersect the actual polygon.
    const qreal length=path.length();
    if(length>0&&strength>0){for(int i=0;i<2;++i){
        const qreal angle=(90.0-phase*360.0+i*180.0)*3.14159265358979323846/180.0;
        const auto center=r.center();const qreal reach=std::hypot(r.width(),r.height());
        const QLineF ray(center,center+QPointF(std::cos(angle)*reach,-std::sin(angle)*reach));
        const QPolygonF polygon=path.toFillPolygon();QPointF point;bool found=false;
        for(int j=1;j<polygon.size();++j){if(ray.intersects(QLineF(polygon[j-1],polygon[j]),&point)==QLineF::BoundedIntersection){found=true;break;}}
        if(!found)continue;
        QRadialGradient bloom(point,43);bloom.setColorAt(0,QColor(255,142,42,qRound(110*strength)));bloom.setColorAt(.25,QColor(255,90,0,qRound(55*strength)));bloom.setColorAt(1,QColor(255,90,0,0));
        p.setPen(Qt::NoPen);p.setBrush(bloom);p.drawEllipse(point,43,43);
        p.setBrush(Qt::NoBrush);QRadialGradient core(point,32);core.setColorAt(0,QColor(255,248,222,qRound(255*strength)));core.setColorAt(.28,QColor(255,170,75,qRound(220*strength)));core.setColorAt(1,QColor(255,110,0,0));p.setPen(QPen(QBrush(core),2.0));p.drawPath(path);
    }}
    p.restore();
}
