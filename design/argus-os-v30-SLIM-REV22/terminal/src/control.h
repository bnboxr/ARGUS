#pragma once
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QTabWidget>
#include <QSpinBox>
#include <QCheckBox>
#include <QComboBox>
#include <QFontDialog>
#include <QPushButton>
#include <QLabel>
#include <QLineEdit>
#include <QColorDialog>
#include <QSettings>
#include <QFont>
#include <QPainter>
#include <QTimer>
#include <QVBoxLayout>
#include "glass.h"

struct ControlOptions {
    int opacity=55, history=12000, corner=18, border=10, orbitSeconds=9, glow=100, fps=60, cursor=0;
    bool blur=true,motion=true,scrollbar=false,blink=true,pasteGuard=true,inactive=false;
    QFont font;
    QString scheme,shell;
    QColor material=QColor(6,6,6), foreground=QColor(224,224,224);
    void load(QSettings &s){corner=qBound(4,s.value("corner",18).toInt(),26);border=qBound(5,s.value("border",10).toInt(),30);orbitSeconds=qBound(2,s.value("orbitSeconds",9).toInt(),30);glow=qBound(0,s.value("glow",100).toInt(),100);fps=qBound(15,s.value("fps",60).toInt(),64);cursor=qBound(0,s.value("cursorShape",0).toInt(),2);pasteGuard=s.value("pasteGuard",true).toBool();inactive=s.value("inactiveMotion",false).toBool();material=s.value("material",material).value<QColor>();foreground=s.value("foreground",foreground).value<QColor>();if(!material.isValid())material=QColor(6,6,6);if(!foreground.isValid())foreground=QColor(224,224,224);}
    void save(QSettings &s)const{s.setValue("corner",corner);s.setValue("border",border);s.setValue("orbitSeconds",orbitSeconds);s.setValue("glow",glow);s.setValue("fps",fps);s.setValue("cursorShape",cursor);s.setValue("pasteGuard",pasteGuard);s.setValue("inactiveMotion",inactive);s.setValue("material",material);s.setValue("foreground",foreground);}
};
class ControlPreview : public QWidget {
public: ControlOptions options; explicit ControlPreview(QWidget *p):QWidget(p){setMinimumHeight(100);auto *t=new QTimer(this);connect(t,&QTimer::timeout,this,QOverload<>::of(&QWidget::update));t->start(33);clock.start();}
protected:void paintEvent(QPaintEvent*)override{QPainter p(this);p.setRenderHint(QPainter::Antialiasing);p.fillRect(rect(),QColor(38,38,38));auto r=QRectF(rect()).adjusted(9,7,-9,-7);auto path=cutPath(r,options.corner);auto c=options.material;c.setAlphaF(options.opacity/100.);p.fillPath(path,c);p.setPen(QPen(QColor(255,112,0),options.border/10.));p.drawPath(path);paintOrbit(p,path,r,options.motion?clock.elapsed()/(1000.*options.orbitSeconds):0,options.glow/100.);p.setFont(options.font);p.setPen(options.foreground);p.drawText(r.adjusted(18,10,-18,-10),Qt::AlignLeft|Qt::AlignTop,"// ARGUS\nargus@ARGUS  ~\n>_ ");}private:QElapsedTimer clock;
};
class ControlDialog:public QDialog{
public: ControlOptions result; ControlDialog(ControlOptions initial,const QStringList &schemes,QWidget *parent):QDialog(parent),result(initial){setWindowTitle("ARGUS // CONTROL CENTER");resize(620,500);auto *root=new QVBoxLayout(this);auto *tabs=new QTabWidget(this);root->addWidget(tabs);auto page=[&](QString title){auto *w=new QWidget;auto *f=new QFormLayout(w);tabs->addTab(w,title);return f;};auto *material=page("Material"),*geometry=page("Geometry"),*animation=page("Animation"),*text=page("Text / colors"),*behavior=page("Behavior");auto spin=[&](QFormLayout*f,QString label,int ControlOptions::*member,int lo,int hi){auto *s=new QSpinBox;s->setRange(lo,hi);s->setValue(result.*member);f->addRow(label,s);connect(s,&QSpinBox::valueChanged,this,[this,member](int v){result.*member=v;refresh();});return s;};auto check=[&](QFormLayout*f,QString label,bool ControlOptions::*member){auto *c=new QCheckBox;c->setChecked(result.*member);f->addRow(label,c);connect(c,&QCheckBox::toggled,this,[this,member](bool v){result.*member=v;refresh();});return c;};auto color=[&](QFormLayout*f,QString label,QColor ControlOptions::*member){auto *b=new QPushButton((result.*member).name());f->addRow(label,b);connect(b,&QPushButton::clicked,this,[this,b,member]{auto c=QColorDialog::getColor(result.*member,this);if(c.isValid()){result.*member=c;b->setText(c.name());refresh();}});};
        spin(material,"Opacity %",&ControlOptions::opacity,40,100);check(material,"Compositor blur",&ControlOptions::blur);color(material,"Glass color",&ControlOptions::material);spin(geometry,"Chamfer (px)",&ControlOptions::corner,4,26);spin(geometry,"Border (tenths of px)",&ControlOptions::border,5,30);check(animation,"Orbit reflection",&ControlOptions::motion);spin(animation,"Orbit cycle (seconds)",&ControlOptions::orbitSeconds,2,30);spin(animation,"Glow %",&ControlOptions::glow,0,100);spin(animation,"Maximum FPS",&ControlOptions::fps,15,64);check(animation,"Animate inactive panes",&ControlOptions::inactive);
        auto *fontButton=new QPushButton(result.font.toString());text->addRow("Font",fontButton);connect(fontButton,&QPushButton::clicked,this,[this,fontButton]{bool ok=false;auto f=QFontDialog::getFont(&ok,result.font,this,"ARGUS font",QFontDialog::MonospacedFonts);if(ok){result.font=f;fontButton->setText(f.toString());refresh();}});auto *spacing=new QSpinBox;spacing->setRange(-10,30);spacing->setValue(result.font.letterSpacingType()==QFont::AbsoluteSpacing?qRound(result.font.letterSpacing()*10):0);text->addRow("Letter spacing (tenths px)",spacing);connect(spacing,&QSpinBox::valueChanged,this,[this](int n){result.font.setLetterSpacing(QFont::AbsoluteSpacing,n/10.);refresh();});color(text,"Foreground override",&ControlOptions::foreground);auto *scheme=new QComboBox;scheme->addItem(result.scheme);scheme->addItems(schemes);scheme->setEditable(true);text->addRow("ANSI scheme / file",scheme);connect(scheme,&QComboBox::currentTextChanged,this,[this](const QString&s){result.scheme=s;refresh();});auto *cursor=new QComboBox;cursor->addItems({"Block","Underline","Beam"});cursor->setCurrentIndex(result.cursor);text->addRow("Cursor",cursor);connect(cursor,&QComboBox::currentIndexChanged,this,[this](int i){result.cursor=i;});check(text,"Blinking cursor",&ControlOptions::blink);spin(behavior,"Scrollback lines",&ControlOptions::history,1000,100000);check(behavior,"Scrollbar",&ControlOptions::scrollbar);check(behavior,"Confirm multiline paste",&ControlOptions::pasteGuard);auto *shell=new QLineEdit(result.shell);behavior->addRow("Shell (new sessions)",shell);connect(shell,&QLineEdit::textChanged,this,[this](const QString&s){result.shell=s;});preview=new ControlPreview(this);root->addWidget(preview);refresh();auto *buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel,this);connect(buttons,&QDialogButtonBox::accepted,this,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,this,&QDialog::reject);root->addWidget(buttons);
    }private:ControlPreview *preview=nullptr;void refresh(){if(preview){preview->options=result;preview->update();}}
};
