#pragma once
#include <QWidget>
#include <QAbstractButton>
#include <QPainterPath>
#include <QElapsedTimer>
#include <QVector>
#include <QLineF>
#include <QTimer>
#include <QVariantAnimation>
#include <functional>
#include <utility>
class QMouseEvent;
class QEnterEvent;

inline constexpr qreal SheetCut=18.0;
inline constexpr int SheetRgb=6;
inline QRectF sheetRect(const QRect &r) { return QRectF(r).adjusted(1.5,1.5,-1.5,-1.5); }

class QPainter;
void paintOrbit(QPainter &,const QPainterPath &,const QRectF &,qreal phase,qreal strength);

QPainterPath cutPath(const QRectF &r, qreal cut);

class GlassButton : public QAbstractButton {
public:
    enum Kind { Tab, Plus, Workspace, Minimize, Maximize, Close };
    GlassButton(Kind kind, const QString &label, QWidget *parent = nullptr);
    QSize sizeHint() const override;
    void setRestored(bool restored);
    void setCloseAction(std::function<void()> action){closeAction=std::move(action);}
protected:
    void paintEvent(QPaintEvent *) override;
    bool hitButton(const QPoint &p) const override;
    void enterEvent(QEnterEvent*) override;
    void leaveEvent(QEvent*) override;
    void mousePressEvent(QMouseEvent*) override;
    void mouseReleaseEvent(QMouseEvent*) override;
private:
    Kind kind;
    QVariantAnimation hoverFade; qreal hoverProgress=0.;
    bool restoreIcon = false;
    bool closingTab=false; std::function<void()> closeAction;
};

class ControlCapsule : public QWidget {
public:
    explicit ControlCapsule(QWidget *parent=nullptr): QWidget(parent) {}
protected:
    void paintEvent(QPaintEvent *) override;
};

class GlassSurface : public QWidget {
public:
    explicit GlassSurface(QWidget *parent = nullptr);
    void setMotion(bool enabled);
    void configure(int corner,int border,int seconds,int glow,int fps,bool inactive=false);
protected:
    void paintEvent(QPaintEvent *) override;
private:
    QElapsedTimer clock;
    bool motion = true; bool animateInactive=false;
    QTimer *timer=nullptr; int corner=18,border=10,seconds=9,glow=100;
    QVector<QLineF> scratches;
};
