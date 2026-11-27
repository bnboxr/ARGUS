#pragma once
#include <QWidget>
#include <QPainter>
#include <QVBoxLayout>
#include <QLabel>
#include <QProgressBar>
#include <QFile>
#include <QTimer>
#include <QRegularExpression>
#include <QStorageInfo>
#include <QDateTime>
#include <QShowEvent>
#include <QHideEvent>
#include <QHBoxLayout>
#include <QPixmap>
#include <QStringList>
#include "argus_brand.h"
#include "glass.h"
// Read-only live Linux telemetry. No shell execution, network or invented status.
class TelemetryPanel final : public QWidget {
    QLabel *load=nullptr,*stamp=nullptr,*tasks=nullptr,*journal=nullptr;
    QStringList entries; int lastBlocked=-1;
    QProgressBar *cpu=nullptr,*mem=nullptr,*disk=nullptr;
    QTimer tick; quint64 previousTotal=0,previousIdle=0;
    static QByteArray read(const QString &path){QFile f(path);return f.open(QIODevice::ReadOnly)?f.readAll():QByteArray();}
    static void unavailable(QProgressBar *b){b->setValue(0);b->setFormat(QStringLiteral("N/A"));}
    static void percent(QProgressBar *b,double v){b->setFormat(QStringLiteral("%p%"));b->setValue(qBound(0,qRound(v),100));}
    void sample(){
        const auto stat=read("/proc/stat");
        auto vals=QString::fromLatin1(stat.split('\n').value(0)).simplified().split(' ');
        if(vals.size()>=9&&vals[0]=="cpu"){
            quint64 total=0;for(int i=1;i<=8;++i)total+=vals[i].toULongLong();
            quint64 idle=vals[4].toULongLong()+vals[5].toULongLong();
            if(previousTotal&&total>previousTotal&&idle>=previousIdle&&idle-previousIdle<=total-previousTotal)percent(cpu,100.*(1.-double(idle-previousIdle)/double(total-previousTotal)));else unavailable(cpu);
            previousTotal=total;previousIdle=idle;
        }else unavailable(cpu);
        auto text=QString::fromLatin1(read("/proc/meminfo"));
        auto t=QRegularExpression("(?m)^MemTotal:\\s+(\\d+)").match(text);
        auto a=QRegularExpression("(?m)^MemAvailable:\\s+(\\d+)").match(text);
        double total=t.captured(1).toDouble(),avail=a.captured(1).toDouble();
        if(t.hasMatch()&&a.hasMatch()&&total>0)percent(mem,100.*(1.-avail/total));else unavailable(mem);
        QStorageInfo root=QStorageInfo::root();root.refresh();
        if(root.isValid()&&root.isReady()&&root.bytesTotal()>0)percent(disk,100.*(1.-double(root.bytesAvailable())/double(root.bytesTotal())));else unavailable(disk);
        auto avg=QString::fromLatin1(read("/proc/loadavg")).simplified().split(' ');
        load->setText(avg.size()>=3?QString("LOAD  %1 / %2 / %3").arg(avg[0],avg[1],avg[2]):QStringLiteral("LOAD  N/A"));
        const auto now=QDateTime::currentDateTime().toString("HH:mm:ss");stamp->setText(QString("LOCAL / %1").arg(now));
        auto running=QRegularExpression("(?m)^procs_running (\\d+)").match(QString::fromLatin1(stat));
        auto blocked=QRegularExpression("(?m)^procs_blocked (\\d+)").match(QString::fromLatin1(stat));
        tasks->setText(QString("RUNNABLE   %1\nBLOCKED    %2\nSCHEDULER  %3").arg(running.hasMatch()?running.captured(1):"N/A",blocked.hasMatch()?blocked.captured(1):"N/A",avg.size()>=4?avg[3]:"N/A"));
        auto event=[&](const QString &msg){entries.append("["+now+"] "+msg);while(entries.size()>3)entries.removeFirst();};
        if(entries.isEmpty())event("LOCAL METRICS ATTACHED");
        if(blocked.hasMatch()&&blocked.captured(1).toInt()!=lastBlocked){lastBlocked=blocked.captured(1).toInt();event(QString("BLOCKED TASKS %1").arg(lastBlocked));}
        journal->setText(entries.join('\n'));
    }
public:
    explicit TelemetryPanel(QWidget *parent=nullptr):QWidget(parent){
        setMinimumWidth(200);setMaximumWidth(465);setAutoFillBackground(false);
        setStyleSheet("QLabel{color:#d9d9d9;background:transparent;font:11px monospace;} QProgressBar{background:#1c1713;border:0px;color:#f5f5f5;text-align:center;height:12px;font:10px monospace;} QProgressBar::chunk{background:qlineargradient(x1:0,y1:0,x2:1,y2:0,stop:0 #963a00,stop:0.65 #ff7900,stop:1 #ffb146);}");
        auto *v=new QVBoxLayout(this);v->setContentsMargins(18,13,18,13);v->setSpacing(8);
        auto heading=[&](const QString &name){auto *label=new QLabel(name,this);label->setStyleSheet("color:#ffad60;font:bold 13px monospace;border-bottom:1px solid #65300d;padding-bottom:5px;");v->addWidget(label);};
        heading("// SYSTEM / LIVE");
        auto *metrics=new QHBoxLayout;auto *left=new QVBoxLayout;left->setSpacing(6);metrics->addLayout(left,1);
        auto add=[&](const QString &name){auto *row=new QHBoxLayout;auto *label=new QLabel(name,this);label->setFixedWidth(43);row->addWidget(label);auto *b=new QProgressBar(this);b->setRange(0,100);b->setFixedHeight(13);unavailable(b);row->addWidget(b,1);left->addLayout(row);return b;};
        cpu=add("CORE");mem=add("MEM");disk=add("DISK");
        auto *mark=new QLabel(this);mark->setFixedSize(62,62);QPixmap icon(62,62);icon.fill(Qt::transparent);{QPainter p(&icon);p.setRenderHint(QPainter::Antialiasing);p.setPen(QPen(QColor(147,61,10),1));p.drawPath(cutPath(QRectF(1,1,60,60),7));drawArgusMark(p,QRectF(7,7,48,48),QColor(255,116,0));}mark->setPixmap(icon);metrics->addWidget(mark,0,Qt::AlignTop);v->addLayout(metrics);
        load=new QLabel(this);load->setWordWrap(true);v->addWidget(load);v->addSpacing(3);heading("// TASKS / LINUX");
        tasks=new QLabel(this);tasks->setWordWrap(true);v->addWidget(tasks);v->addStretch(1);heading("// LOG / TELEMETRY");
        journal=new QLabel(this);journal->setWordWrap(true);v->addWidget(journal);stamp=new QLabel(this);v->addWidget(stamp);
        tick.setInterval(1000);connect(&tick,&QTimer::timeout,this,[this]{if(isVisible()&&!window()->isMinimized())sample();});
    }
    void setForeground(const QColor &color){
        if(!color.isValid())return;
        QString sheet=styleSheet();
        const QString prefix="QLabel{color:";
        const int start=sheet.indexOf(prefix);
        if(start>=0){const int value=start+prefix.size();const int end=sheet.indexOf(';',value);if(end>value){sheet.replace(value,end-value,color.name());setStyleSheet(sheet);}}
    }
protected:
    void showEvent(QShowEvent *e)override{QWidget::showEvent(e);previousTotal=0;sample();tick.start();}
    void hideEvent(QHideEvent *e)override{tick.stop();QWidget::hideEvent(e);}
    void paintEvent(QPaintEvent*)override{QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.setPen(QPen(QColor(255,119,0,190),1));p.setBrush(Qt::NoBrush);p.drawPath(cutPath(QRectF(rect()).adjusted(.5,.5,-.5,-.5),9));}
};
