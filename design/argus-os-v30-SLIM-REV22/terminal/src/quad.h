#pragma once
#include <QWidget>
#include <QPainter>
#include <QPolygonF>
#include <QFont>
#include <QLayout>
#include <QMouseEvent>
#include <QVBoxLayout>
#include <QResizeEvent>
#include <QPointer>
#include <QLabel>
#include <QStringList>
#include <utility>
#include <QSettings>
#include <QTimer>
#include <QVariantAnimation>
#include <QEasingCurve>
#include <QRegion>
#include <QJsonObject>
#include <QJsonArray>
#include <array>
#include <functional>
#include <algorithm>
#include <memory>
#include "glass.h"

// One sheet, four outline-only session frames. No extra background fill.
class PaneFrame final : public QWidget {
public:
    PaneFrame(int i,QWidget *parent):QWidget(parent),slot(i),shape(i) {
        setAutoFillBackground(false);
        box=new QVBoxLayout(this);box->setContentsMargins(14,25,14,14);box->setSpacing(0);box->setSizeConstraint(QLayout::SetNoConstraint);
        clock.start(); timer=new QTimer(this); timer->setInterval(17);
        connect(timer,&QTimer::timeout,this,[this]{if((active||inactive)&&motion&&isVisible()&&!window()->isMinimized()){
            QRegion ring(rect());ring-=QRegion(rect().adjusted(12,12,-12,-12));update(ring);
        }});timer->start();
    }
    void mount(QWidget *term){child=term;box->addWidget(term);term->show();}
    QWidget *release(){auto *w=child.data();if(w){box->removeWidget(w);w->hide();w->setParent(nullptr);}child=nullptr;return w;}
    void setActive(bool a){active=a;update();}
    void setMotion(bool on){motion=on;update();}
    void configure(int c,int b,int sec,int g,int fps,bool in){corner=c;border=b;seconds=sec;glow=g;inactive=in;timer->setInterval(qRound(1000.0/fps));update();}
    void setStatus(QString s){status=std::move(s);update();}
    void setShape(int s){shape=qBound(0,s,3);update();}
    int style() const{return shape;}
    static QString name(int s){return QStringList{"SLASH","HEX","BOXCUT","ELITE"}.value(s);}
protected:
    void paintEvent(QPaintEvent*) override {
        QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.setBrush(Qt::NoBrush);
        QRectF r=QRectF(rect()).adjusted(1,1,-1,-1);qreal x=r.left(),y=r.top(),a=r.right(),b=r.bottom();
        qreal c=qMin(qreal(corner),qMin(r.width(),r.height())/5);
        QPainterPath path;
        if(shape==0){path.moveTo(x+c,y);path.lineTo(a-c,y);path.lineTo(a,y+c);path.lineTo(a,b);path.lineTo(x,b);path.lineTo(x,y+c);path.closeSubpath();}
        else if(shape==1){path=cutPath(r,c);}
        else if(shape==2){path.moveTo(x,y);path.lineTo(a,y);path.lineTo(a,b-c);path.lineTo(a-c,b);path.lineTo(x+c,b);path.lineTo(x,b-c);path.closeSubpath();}
        else {path.moveTo(x+c,y);path.lineTo(a,y);path.lineTo(a,b-c);path.lineTo(a-c,b);path.lineTo(x,b);path.lineTo(x,y+c);path.closeSubpath();}
        p.setPen(QPen(QColor(255,112,0,active?235:110),border/10.));p.drawPath(path);
        paintOrbit(p,path,r,motion&&(active||inactive)?clock.elapsed()/(1000.*seconds)+slot*.13:.125,(active?.82:.24)*glow/100.);
        QFont f=font();f.setPixelSize(10);f.setLetterSpacing(QFont::AbsoluteSpacing,1.2);p.setFont(f);
        p.setPen(QColor(active?255:200,active?148:200,active?43:200,active?245:190));p.drawText(QRectF(19,3,width()-38,19),Qt::AlignVCenter|Qt::AlignLeft,QString("%1  /  %2").arg(slot+1,2,10,QChar('0')).arg(name(shape))+(status.isEmpty()?QString():" / "+status));
        p.setPen(QPen(QColor(220,89,0,active?150:60),.8));p.drawLine(QPointF(16,22),QPointF(width()-16,22));
        if(shape==3){p.setPen(QPen(QColor(220,220,220,100),.8));for(int i=0;i<3;++i)p.drawLine(QPointF(a-38+i*8,b-4),QPointF(a-32+i*8,b-10));}
    }
private:
    QString status;int slot,shape; bool active=false,motion=true,inactive=false; QTimer *timer=nullptr;int corner=18,border=10,seconds=9,glow=100; QElapsedTimer clock;QVBoxLayout *box=nullptr;QPointer<QWidget> child;
};

class QuadHandle final : public QWidget {
public:
    QuadHandle(int mode,QWidget *parent,std::function<void(QPoint)> fn):QWidget(parent),kind(mode),move(std::move(fn)){
        setCursor(kind==0?Qt::SizeVerCursor:kind==3?Qt::SizeAllCursor:Qt::SizeHorCursor);
        setAttribute(Qt::WA_Hover);
        setToolTip(kind==0?"Drag up/down":kind==3?"Drag diagonally: both axes":"Drag left/right");
    }
protected:
    void mousePressEvent(QMouseEvent *e)override{if(e->button()==Qt::LeftButton){dragging=true;grabMouse();e->accept();}}
    void mouseMoveEvent(QMouseEvent *e)override{if(dragging)move(parentWidget()->mapFromGlobal(e->globalPosition().toPoint()));}
    void mouseReleaseEvent(QMouseEvent *e)override{if(dragging&&e->button()==Qt::LeftButton){dragging=false;releaseMouse();e->accept();}}
    void paintEvent(QPaintEvent*)override{QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.setPen(QPen(QColor(200,200,200,underMouse()?210:90),1));auto c=rect().center();if(kind==3){QPolygonF d;d<<QPointF(c.x(),c.y()-5)<<QPointF(c.x()+5,c.y())<<QPointF(c.x(),c.y()+5)<<QPointF(c.x()-5,c.y());p.setBrush(QColor(180,180,180,130));p.drawPolygon(d);}else if(kind==0)p.drawLine(c.x()-qMin(22,width()/2),c.y(),c.x()+qMin(22,width()/2),c.y());else p.drawLine(c.x(),c.y()-qMin(22,height()/2),c.x(),c.y()+qMin(22,height()/2));}
private:int kind;bool dragging=false;std::function<void(QPoint)> move;
};
// A binary split tree, one workspace per tab group. Terminal widgets are
// reparented, never restarted, when a divider is added or removed.
class QuadWorkspace final : public QWidget {
    struct Node {
        int slot=-1;
        Qt::Orientation orientation=Qt::Horizontal;
        double ratio=.5;
        QRect area;
        std::unique_ptr<Node> a,b;
        QuadHandle *handle=nullptr;
        explicit Node(int i=-1):slot(i){}
        ~Node(){delete handle;}
        bool leaf()const{return slot>=0;}
    };
public:
    explicit QuadWorkspace(QWidget *parent):QWidget(parent){
        setAutoFillBackground(false);setMinimumSize(300,150);
        for(int i=0;i<4;++i){frames[i]=new PaneFrame(i,this);frames[i]->hide();}
        splitMotion.setDuration(180);splitMotion.setEasingCurve(QEasingCurve::OutCubic);
        connect(&splitMotion,&QVariantAnimation::valueChanged,this,[this](const QVariant &v){if(animatedNode){animatedNode->ratio=v.toDouble();arrange();}});
        connect(&splitMotion,&QVariantAnimation::finished,this,[this]{animatedNode=nullptr;});
        center=new QuadHandle(3,this,[this](QPoint p){
            stopSplitMotion();
            if(locked||!grid())return;
            adjust(root.get(),p);adjust(root->a.get(),p);adjust(root->b.get(),p);arrange();
        });center->hide();
    }
    int count()const{int n=0;for(auto &t:terms)if(t)++n;return n;}
    QWidget *first()const{for(auto &t:terms)if(t)return t.data();return nullptr;}
    void mountFirst(QWidget *w){if(root||!w)return;root=std::make_unique<Node>(0);mount(0,w);arrange();}
    bool split(QWidget *source,QWidget *w,Qt::Orientation orientation){
        stopSplitMotion();
        int i=indexOf(source),free=-1;if(i<0||!w)return false;
        for(int j=0;j<4;++j)if(!terms[j]){free=j;break;}if(free<0)return false;
        auto *leaf=find(root,i);if(!leaf)return false;
        auto branch=std::make_unique<Node>();branch->orientation=orientation;
        branch->a=std::move(*leaf);branch->b=std::make_unique<Node>(free);
        auto *node=branch.get();
        node->handle=new QuadHandle(orientation==Qt::Horizontal?1:0,this,[this,node](QPoint p){stopSplitMotion();adjust(node,p);arrange();});
        *leaf=std::move(branch);mount(free,w);
        if(motionAllowed && window()->isVisible() && !focused){
            animatedNode=node;node->ratio=.80;arrange();
            splitMotion.setStartValue(.80);splitMotion.setEndValue(.5);splitMotion.start();
        }else arrange();
        return true;
    }
    QWidget *release(int i){
        stopSplitMotion();
        if(i<0||i>=4||!terms[i])return nullptr;
        auto *w=frames[i]->release();frames[i]->hide();terms[i]=nullptr;
        if(focused==w)focused=nullptr;prune(root,i);arrange();return w;
    }
    int indexOf(const QWidget *w)const{if(!w)return -1;for(int i=0;i<4;++i)if(terms[i].data()==w)return i;return -1;}
    QWidget *term(int i)const{return i>=0&&i<4?terms[i].data():nullptr;}
    void active(QWidget *w){if(focused&&focused!=w){focused=w;arrange();}for(int i=0;i<4;++i)frames[i]->setActive(terms[i]&&terms[i].data()==w);}
    void setStatus(QWidget*w,QString s){int i=indexOf(w);if(i>=0)frames[i]->setStatus(s);}
    void shape(QWidget *w,int s){int i=indexOf(w);if(i>=0)frames[i]->setShape(s);}
    void reset(){stopSplitMotion();resetNode(root.get());arrange();}
    void configure(int c,int b,int sec,int g,int fps,bool in){for(auto *f:frames)f->configure(c,b,sec,g,fps,in);}
    void lock(bool on){stopSplitMotion();locked=on;arrange();} bool isLocked()const{return locked;}
    void restoreFocus(){stopSplitMotion();focused=nullptr;arrange();}
    void focusOnly(QWidget *w){stopSplitMotion();focused=focused==w?nullptr:w;arrange();} bool isFocused()const{return !focused.isNull();}
    void swapPanes(QWidget *a,QWidget *b){int i=indexOf(a),j=indexOf(b);if(i<0||j<0||i==j)return;auto *x=frames[i]->release();auto *y=frames[j]->release();terms[i]=y;terms[j]=x;frames[i]->mount(y);frames[j]->mount(x);active(a);arrange();}
    QJsonObject layoutDescription(const std::function<QString(QWidget*)>& dir)const{return describe(root.get(),dir);}
    void setRatio(QWidget *a,QWidget *b,double ratio){stopSplitMotion();auto *n=common(root.get(),indexOf(a),indexOf(b));if(n){n->ratio=qBound(.1,ratio,.9);arrange();}}

    void setMotion(bool on){motionAllowed=on;if(!on)stopSplitMotion();for(auto *f:frames)f->setMotion(on);}
    void setPaneMotion(QWidget*w,bool on){int i=indexOf(w);if(i>=0)frames[i]->setMotion(on);}
protected:void resizeEvent(QResizeEvent *e)override{QWidget::resizeEvent(e);arrange();}
private:
    std::array<PaneFrame*,4> frames{};std::array<QPointer<QWidget>,4> terms{};
    std::unique_ptr<Node> root;
    QVariantAnimation splitMotion;Node *animatedNode=nullptr;bool motionAllowed=true;
    void stopSplitMotion(){splitMotion.stop();if(animatedNode){animatedNode->ratio=.5;animatedNode=nullptr;arrange();}}
    QuadHandle *center=nullptr;bool locked=false;QPointer<QWidget> focused;
    QJsonObject describe(Node *n,const std::function<QString(QWidget*)>& dir)const{if(!n)return {};if(n->leaf())return {{"dir",dir(terms[n->slot])},{"shape",frames[n->slot]->style()}};return {{"orientation",n->orientation==Qt::Horizontal?"right":"down"},{"ratio",n->ratio},{"a",describe(n->a.get(),dir)},{"b",describe(n->b.get(),dir)}};}
    static bool contains(Node*n,int i){return n&&(n->leaf()?n->slot==i:contains(n->a.get(),i)||contains(n->b.get(),i));}
    static Node* common(Node*n,int a,int b){if(!n||n->leaf()||!contains(n,a)||!contains(n,b))return nullptr;if(auto*x=common(n->a.get(),a,b))return x;if(auto*x=common(n->b.get(),a,b))return x;return n;}
    static void hideHandles(Node*n){if(!n||n->leaf())return;n->handle->hide();hideHandles(n->a.get());hideHandles(n->b.get());}

    void mount(int i,QWidget *w){terms[i]=w;frames[i]->setShape(i);frames[i]->mount(w);frames[i]->show();}
    static std::unique_ptr<Node>* find(std::unique_ptr<Node>& n,int i){
        if(!n)return nullptr;if(n->leaf())return n->slot==i?&n:nullptr;
        if(auto *p=find(n->a,i))return p;return find(n->b,i);
    }
    static void prune(std::unique_ptr<Node>& n,int i){
        if(!n)return;if(n->leaf()){if(n->slot==i)n.reset();return;}
        prune(n->a,i);prune(n->b,i);
        if(!n->a||!n->b){auto survivor=n->a?std::move(n->a):std::move(n->b);n=std::move(survivor);}
    }
    static void resetNode(Node *n){if(!n||n->leaf())return;n->ratio=.5;resetNode(n->a.get());resetNode(n->b.get());}
    int position(Node *n,int raw)const{
        int span=n->orientation==Qt::Horizontal?n->area.width():n->area.height();
        int min=qMin(n->orientation==Qt::Horizontal?155:85,qMax(0,(span-10)/2));
        return qBound(min,raw,qMax(min,span-min));
    }
    void adjust(Node *n,QPoint p){if(locked||!n||n->leaf())return;bool horizontal=n->orientation==Qt::Horizontal;
        int span=horizontal?n->area.width():n->area.height();if(span<1)return;
        n->ratio=double(position(n,horizontal?p.x()-n->area.x():p.y()-n->area.y()))/span;
    }
    void layoutNode(Node *n,QRect r){if(!n)return;n->area=r;if(n->leaf()){frames[n->slot]->setGeometry(r);return;}
        constexpr int g=5;bool h=n->orientation==Qt::Horizontal;
        int span=h?r.width():r.height(),v=position(n,qRound(span*n->ratio));
        int before=qMax(0,v-g),after=qMin(span,v+g);
        if(h){layoutNode(n->a.get(),QRect(r.x(),r.y(),before,r.height()));layoutNode(n->b.get(),QRect(r.x()+after,r.y(),span-after,r.height()));n->handle->setGeometry(r.x()+before,r.y(),after-before,r.height());}
        else{layoutNode(n->a.get(),QRect(r.x(),r.y(),r.width(),before));layoutNode(n->b.get(),QRect(r.x(),r.y()+after,r.width(),span-after));n->handle->setGeometry(r.x(),r.y()+before,r.width(),after-before);}
        n->handle->setVisible(!locked);n->handle->raise();
    }
    bool grid()const{return root&&!root->leaf()&&root->a&&!root->a->leaf()&&root->b&&!root->b->leaf()&&root->a->orientation!=root->orientation&&root->b->orientation!=root->orientation;}
    void arrange(){if(!root||width()<30||height()<30){center->hide();return;}for(int i=0;i<4;++i)frames[i]->setVisible(terms[i]&&(!focused||terms[i]==focused));if(focused){hideHandles(root.get());center->hide();int i=indexOf(focused);if(i>=0)frames[i]->setGeometry(rect());return;}layoutNode(root.get(),rect());
        if(!locked&&grid()){
            QPoint p=root->orientation==Qt::Vertical?QPoint(root->a->handle->geometry().center().x(),root->handle->geometry().center().y()):QPoint(root->handle->geometry().center().x(),root->a->handle->geometry().center().y());
            center->setGeometry(p.x()-8,p.y()-8,16,16);center->show();center->raise();
        }else center->hide();
    }
};
