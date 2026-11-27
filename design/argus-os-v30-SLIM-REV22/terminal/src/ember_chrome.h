#pragma once
#include <QWidget>
#include <QEvent>
#include <QPainter>
#include <QLinearGradient>
#include <QMouseEvent>
#include <QWindow>
#include <QTimer>
#include <QElapsedTimer>
#include <cmath>
#include "glass.h"
#include "argus_brand.h"

// Separate, integrated title strip. All original window controls remain live.
class EmberTitle final : public QWidget {
public:
    explicit EmberTitle(QWidget *parent=nullptr):QWidget(parent){setMinimumWidth(180);setFixedHeight(43);setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Fixed);}
protected:
    void paintEvent(QPaintEvent*) override {
        QPainter p(this);p.setRenderHint(QPainter::Antialiasing);
        QPainterPath band; band.moveTo(0,0);band.lineTo(qMin(width()-15,405),0);band.lineTo(qMin(width()-1,452),height()-1);band.lineTo(0,height()-1);band.closeSubpath();
        QLinearGradient fill(0,0,width(),height());fill.setColorAt(0,QColor(34,28,24,110));fill.setColorAt(.7,QColor(11,11,11,65));fill.setColorAt(1,QColor(0,0,0,0));p.fillPath(band,fill);
        p.setPen(QPen(QColor(125,77,49,160),.75));p.drawPath(band);
        drawArgusMark(p,QRectF(13,5,37,37),QColor(255,115,0));
        QFont f("monospace");f.setPixelSize(16);f.setLetterSpacing(QFont::AbsoluteSpacing,3);p.setFont(f);p.setPen(QColor(244,239,235));p.drawText(QRectF(62,0,230,height()),Qt::AlignVCenter,"A // ARGUS");
        if(width()>350){p.setPen(QPen(QColor(111,59,24,100),1));for(int i=0;i<12;++i)p.drawLine(QPointF(272+i*7,29),QPointF(286+i*7,15));}
    }
    void mousePressEvent(QMouseEvent*e)override{if(e->button()==Qt::LeftButton&&window()->windowHandle())window()->windowHandle()->startSystemMove();}
    void mouseDoubleClickEvent(QMouseEvent*e)override{if(e->button()==Qt::LeftButton){if(window()->isMaximized())window()->showNormal();else window()->showMaximized();}}
};

// An independent decorative footer, never drawn over PTY characters.
class EmberWave final : public QWidget {
    QElapsedTimer clock; QTimer tick; bool motion=true, inactive=false;
public:
    explicit EmberWave(QWidget *parent=nullptr):QWidget(parent){setFixedHeight(45);setAttribute(Qt::WA_TransparentForMouseEvents);clock.start();tick.setInterval(33);connect(&tick,&QTimer::timeout,this,[this]{if(motion&&isVisible()&&!window()->isMinimized()&&(inactive||window()->isActiveWindow()))update();});tick.start();}
    void setMotion(bool on){motion=on;update();}
    void configure(int fps,bool animateInactive){inactive=animateInactive;tick.setInterval(qMax(16,qRound(1000.0/qMin(60,fps))));update();}
protected:
    void paintEvent(QPaintEvent*)override{
        QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.setClipRect(rect());const qreal t=motion?clock.elapsed()/1000.:0.;
        const int n=qMax(1,width()/5);
        for(int row=0;row<7;++row){QPainterPath wave;
            for(int i=0;i<=n;++i){qreal x=width()*i/qreal(n),u=x/qMax(1,width());qreal y=height()-4-row*3.1-(9+row*.7)*std::sin(u*9.0-t*.55+row*.24)*(.35+.65*u);if(i==0)wave.moveTo(x,y);else wave.lineTo(x,y);if(i%2==0){p.setPen(Qt::NoPen);p.setBrush(QColor(255,106,0,25+row*5));p.drawEllipse(QPointF(x,y),.65,.65);}}
            p.setBrush(Qt::NoBrush);p.setPen(QPen(QColor(255,113,0,row==6?135:24+row*3),row==6?.85:.55));p.drawPath(wave);
        }
        p.setPen(QPen(QColor(255,120,0,170),1.4));for(int i=0;i<5;++i)p.drawLine(QPointF(width()-53+i*8,7),QPointF(width()-45+i*8,1));
    }
};

// Single thin content perimeter, above the PTY but transparent to mouse/input.
class EmberContentEdge final : public QWidget {
public:
    explicit EmberContentEdge(QWidget *parent):QWidget(parent){setAttribute(Qt::WA_TransparentForMouseEvents);setAttribute(Qt::WA_NoSystemBackground);parent->installEventFilter(this);setGeometry(parent->rect());raise();}
protected:
    bool eventFilter(QObject *o,QEvent *e)override{if(o==parentWidget()&&e->type()==QEvent::Resize){setGeometry(parentWidget()->rect());raise();}return QWidget::eventFilter(o,e);}
    void paintEvent(QPaintEvent*)override{QPainter p(this);p.setRenderHint(QPainter::Antialiasing);auto r=QRectF(rect()).adjusted(.8,.8,-.8,-.8);auto shape=cutPath(r,12);p.setBrush(Qt::NoBrush);p.setPen(QPen(QColor(255,120,0,155),1));p.drawPath(shape);p.setPen(QPen(QColor(255,160,55,220),1));p.drawLine(r.left()+3,r.bottom()-16,r.left()+13,r.bottom()-6);p.drawLine(r.right()-16,r.top()+3,r.right()-6,r.top()+13);}
};
