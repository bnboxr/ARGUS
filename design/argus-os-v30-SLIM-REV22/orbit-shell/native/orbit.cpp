// ARGUS native decoration, built against the installed KDecoration3 ABI.
#include <KDecoration3/Decoration>
#include <KDecoration3/DecorationButton>
#include <KDecoration3/DecoratedWindow>
#include <KDecoration3/DecorationSettings>
#include <KPluginFactory>
#include <QPainter>
#include <QPainterPath>
#include <QConicalGradient>
#include <QLinearGradient>
#include <QElapsedTimer>
#include <QTimer>
#include <QRegion>
#include <QVariant>
#include <QFontMetricsF>
#include <array>
using namespace KDecoration3;
namespace {
QPainterPath outline(QRectF r, qreal b) {
    b=qMin(b,qMin(r.width()/4,r.height()/4)); QPainterPath p;
    p.moveTo(r.left()+b,r.top()); p.lineTo(r.right()-b,r.top()); p.lineTo(r.right(),r.top()+b);
    p.lineTo(r.right(),r.bottom()-b); p.lineTo(r.right()-b,r.bottom()); p.lineTo(r.left()+b,r.bottom());
    p.lineTo(r.left(),r.bottom()-b); p.lineTo(r.left(),r.top()+b); p.closeSubpath(); return p;
}
class Button final : public DecorationButton {
public:
    Button(DecorationButtonType type, Decoration *d): DecorationButton(type,d,d) {
        connect(this,&DecorationButton::hoveredChanged,this,[this]{update();});
        connect(this,&DecorationButton::pressedChanged,this,[this]{update();});
        connect(this,&DecorationButton::checkedChanged,this,[this]{update();});
    }
    void paint(QPainter *p,const QRectF &) override {
        if (!isVisible()) return;
        p->save(); p->setRenderHint(QPainter::Antialiasing);
        QRectF r=geometry().adjusted(1,1,-1,-1); auto c=r.center();
        p->setPen(QPen(QColor(255,119,0,isHovered()?220:80),.8));
        p->setBrush(isPressed()?QColor(126,45,0,190):isHovered()?QColor(80,30,0,155):QColor(0,0,0,0));
        p->drawPath(outline(r,4)); p->setBrush(Qt::NoBrush);
        p->setPen(QPen(QColor(225,225,225,isEnabled()?240:70),1.1));
        if(type()==DecorationButtonType::Close){p->drawLine(c+QPointF(-3,-3),c+QPointF(3,3));p->drawLine(c+QPointF(-3,3),c+QPointF(3,-3));}
        else if(type()==DecorationButtonType::Minimize)p->drawLine(c+QPointF(-4,2),c+QPointF(4,2));
        else {p->drawRect(QRectF(c-QPointF(3.5,3.5),QSizeF(7,7)));if(isChecked())p->drawLine(c+QPointF(-5,-5),c+QPointF(1,-5));}
        p->restore();
    }
};
}
class OrbitDecoration final : public Decoration {
    Q_OBJECT
public:
    OrbitDecoration(QObject *parent,const QVariantList &args):Decoration(parent,args){}
    bool init() override {
        buttons={new Button(DecorationButtonType::Minimize,this),new Button(DecorationButtonType::Maximize,this),new Button(DecorationButtonType::Close,this)};
        setOpaque(false); clock.start(); timer.setInterval(33); timer.setTimerType(Qt::CoarseTimer);
        connect(&timer,&QTimer::timeout,this,[this]{update();});
        connect(window(),&DecoratedWindow::activeChanged,this,[this]{activity();});
        connect(window(),&DecoratedWindow::sizeChanged,this,[this]{layout();});
        connect(window(),&DecoratedWindow::maximizedChanged,this,[this]{layout();});
        connect(window(),&DecoratedWindow::captionChanged,this,[this]{update(titleBar());});
        connect(this,&Decoration::bordersChanged,this,[this]{layoutControls();});
        layout(); activity(); return true;
    }
    void paint(QPainter *p,const QRectF &area) override {
        const QRectF r=rect().adjusted(.5,.5,-.5,-.5); if(r.width()<2||r.height()<2)return;
        const auto shape=outline(r,window()->isMaximized()?0:7);
        const QRectF client(borderLeft(),borderTop(),qMax(0.,rect().width()-borderLeft()-borderRight()),qMax(0.,rect().height()-borderTop()-borderBottom()));
        QPainterPath clientPath; clientPath.addRect(client); const auto rim=shape.subtracted(clientPath);
        p->save(); p->setClipRect(area,Qt::IntersectClip);
        p->setCompositionMode(QPainter::CompositionMode_Source);p->fillRect(area,Qt::transparent);p->setCompositionMode(QPainter::CompositionMode_SourceOver);
        p->setRenderHint(QPainter::Antialiasing);p->save();p->setClipPath(rim,Qt::IntersectClip);
        p->fillPath(rim,QColor(6,6,6,140));
        QLinearGradient header(0,0,0,borderTop());
        header.setColorAt(0,QColor(60,24,5,112));header.setColorAt(1,QColor(6,6,6,12));
        p->fillRect(QRectF(0,0,r.width(),borderTop()),header);
        p->setBrush(Qt::NoBrush);p->setPen(QPen(QColor(208,84,0,190),1));p->drawPath(shape);
        const bool active=window()->isActive();
        QConicalGradient g(r.center(),90.-(active?clock.elapsed()%9000/25.:45.));
        const std::array<qreal,17> stops{0,.032,.075,.15,.25,.35,.425,.468,.5,.532,.575,.65,.75,.85,.925,.968,1};
        // Two opposing highlights, with soft shoulders; only decoration pixels are touched.
        for(int layer=0;layer<4;layer++){
            const qreal gain=(active?1.:.40)*(layer==0?.16:layer==1?.42:1.);
            const std::array<int,17> a{255,190,68,8,0,8,68,190,255,190,68,8,0,8,68,190,255};
            for(unsigned i=0;i<stops.size();++i)g.setColorAt(stops[i],QColor(255,layer==3?239:layer==2?177:90,layer==3?197:layer==2?70:0,qRound((layer==3?(i==0||i==8||i==16?255:0):a[i])*gain)));
            p->setPen(QPen(QBrush(g),layer==0?22.:layer==1?8.:layer==2?2.:.85));p->drawPath(shape);
        }
        p->restore();
        p->setFont(settings()->font());p->setPen(QColor(active?224:148,active?224:148,active?224:148));
        const QRectF title(15,0,qMax(0.,rect().width()-100),borderTop());
        p->drawText(title,Qt::AlignVCenter|Qt::AlignLeft,QFontMetricsF(p->font()).elidedText(window()->caption(),Qt::ElideRight,title.width()));
        for(auto b:buttons)b->paint(p,area);
        p->restore();
    }
private:
    void activity(){if(window()->isActive())timer.start();else timer.stop();update();}
    void layout(){const bool max=window()->isMaximized();setBorders(QMarginsF(max?0:8,27,max?0:8,max?0:8));setResizeOnlyBorders(QMarginsF(0,0,0,0));layoutControls();}
    void layoutControls(){
        const qreal w=rect().width(),h=rect().height();
        setTitleBar(QRectF(0,0,w,borderTop()));
        for(unsigned i=0;i<buttons.size();i++)buttons[i]->setGeometry(QRectF(qMax(0.,w-9-22.*(3-i)),5,22,16));
        QRegion region(QRect(0,0,qRound(w),qRound(h)));
        region-=QRegion(QRect(qRound(borderLeft()),qRound(borderTop()),qMax(0,qRound(w-borderLeft()-borderRight())),qMax(0,qRound(h-borderTop()-borderBottom()))));
        setBlurRegion(region);update();
    }
    std::array<Button*,3> buttons{}; QElapsedTimer clock; QTimer timer;
};
K_PLUGIN_FACTORY_WITH_JSON(ArgusOrbitFactory,"orbit.json",registerPlugin<OrbitDecoration>();)
#include "orbit.moc"
