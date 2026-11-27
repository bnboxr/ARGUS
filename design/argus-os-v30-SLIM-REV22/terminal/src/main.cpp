#include "glass.h"
#include "quad.h"
#include "control.h"
#include "telemetry.h"
#include "ember_chrome.h"
#include <QDesktopServices>
#include <QUrl>
#include <QFile>
#include <QSet>
#include <QPlainTextEdit>
#include <QRegularExpression>
#include <QCryptographicHash>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QBuffer>
#include <QTemporaryFile>
#include <QDateTime>
#include <QKeySequenceEdit>
#include <QList>
#include <qtermwidget.h>
#include <QApplication>
#include <QWidget>
#include <QWindow>
#include <QPainter>
#include <QMouseEvent>
#include <QResizeEvent>
#include <QShowEvent>
#include <QCloseEvent>
#include <QHBoxLayout>
#include <QVBoxLayout>
#include <QStackedWidget>
#include <QScrollArea>
#include <QScrollBar>
#include <QButtonGroup>
#include <QShortcut>
#include <QMessageBox>
#include <QDir>
#include <QFileInfo>
#include <QFontDatabase>
#include <QStandardPaths>
#include <QProcessEnvironment>
#include <QSettings>
#include <QCommandLineParser>
#include <QTimer>
#include <QRegion>
#include <QHash>
#include <QLinearGradient>
#include <QPolygonF>
#include <QKeySequence>
#include <QScreen>
#include <QPalette>
#include <QMenu>
#include <QAction>
#include <QIcon>
#include <QInputDialog>
#include <QDebug>
#include <QContextMenuEvent>
#include <QFontDialog>
#include <QClipboard>
#include <QProcess>
#include <QCursor>
#include <QFileDialog>
#include <QSaveFile>
#include <QPointer>
#include <utility>
#ifdef ARGUS_KWIN_BLUR
#include <KWindowEffects>
#endif

static QSettings preferences() { return QSettings(QStringLiteral("Obsidian"), QStringLiteral("ArgusTerminal")); }

// Existing actions and keyboard navigation remain Qt-owned.
class EmberMenu : public QMenu {
public:
    using QMenu::QMenu;
    static QMenu *sub(QMenu *parent,const QString &title) {
        auto *child=new EmberMenu(title,parent);
        child->setStyleSheet(parent->styleSheet());
        parent->addMenu(child);return child;
    }
protected:
    void paintEvent(QPaintEvent *e) override {
        QMenu::paintEvent(e);
        QPainter p(this);p.setRenderHint(QPainter::Antialiasing);
        p.setPen(QPen(QColor(255,119,0,180),1));p.setBrush(Qt::NoBrush);
        p.drawPath(cutPath(QRectF(rect()).adjusted(.5,.5,-.5,-.5),7));
    }
    void resizeEvent(QResizeEvent *e) override {
        QMenu::resizeEvent(e);
        if(width()>18 && height()>18)
            setMask(QRegion(cutPath(QRectF(rect()),7).toFillPolygon().toPolygon()));
    }
};

class Rail : public QWidget {
public:
    explicit Rail(QWidget *parent=nullptr): QWidget(parent) { setMinimumWidth(42); setSizePolicy(QSizePolicy::Expanding,QSizePolicy::Preferred); }
protected:
    void paintEvent(QPaintEvent *) override {
        QPainter p(this); p.setRenderHint(QPainter::Antialiasing); const qreal y=height()/2.;
        QLinearGradient edge(0,0,width(),0);
        edge.setColorAt(0,QColor(169,63,0,80)); edge.setColorAt(.48,QColor(255,119,0,190)); edge.setColorAt(1,QColor(169,63,0,85));
        p.setPen(QPen(edge,1));
        p.drawLine(QPointF(0,y),QPointF(width()-28,y));
        p.setPen(QPen(QColor(255,119,0,170),.8));
        for(int i=0;i<3;++i) {qreal x=width()-26+i*8;p.drawLine(QPointF(x,y+3),QPointF(x+6,y-3));}
    }
    void mousePressEvent(QMouseEvent *e) override {
        if(e->button()==Qt::LeftButton && window()->windowHandle()) window()->windowHandle()->startSystemMove();
    }
    void mouseDoubleClickEvent(QMouseEvent *e) override {
        if(e->button()==Qt::LeftButton) { if(window()->isMaximized()) window()->showNormal(); else window()->showMaximized(); }
    }
};

class ArgusWindow : public QWidget {
public:
    ArgusWindow(QString dir, bool motion, int opacity, bool blur, QString scheme, QString shell, QStringList command = {}, bool hold = false, bool startQuad = false, bool empty = false)
        : initialDir(std::move(dir)), schemeOverride(std::move(scheme)), shellProgram(std::move(shell)), initialCommand(std::move(command)), opacityPercent(opacity), blurEnabled(blur), motionEnabled(motion), holdInitial(hold) {
        setWindowFlags(Qt::Window|Qt::FramelessWindowHint);
        setAttribute(Qt::WA_TranslucentBackground);
        setAutoFillBackground(false); setMouseTracking(true);
        setWindowTitle("ARGUS // Glass Terminal"); setMinimumSize(540,280);
        const QSize available=QGuiApplication::primaryScreen()->availableGeometry().size();
        resize(qMin(1180,available.width()-44),qMin(570,available.height()-70));
        auto root=new QVBoxLayout(this); root->setContentsMargins(22,9,22,22); root->setSpacing(5);
        auto *titleRow=new QHBoxLayout;titleRow->setContentsMargins(0,0,0,0);titleRow->setSpacing(8);
        titleRow->addWidget(new EmberTitle(this),1);root->addLayout(titleRow);
        auto bar=new QWidget(this); bar->setAutoFillBackground(false); auto header=new QHBoxLayout(bar); header->setContentsMargins(0,0,0,0); header->setSpacing(5);
        auto scroll=new QScrollArea(bar); scroll->setFrameShape(QFrame::NoFrame); scroll->setWidgetResizable(true);
        scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff); scroll->setVerticalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
        scroll->setStyleSheet("QScrollArea{background:transparent;border:0;}"); scroll->setAutoFillBackground(false); scroll->viewport()->setAutoFillBackground(false); scroll->viewport()->setStyleSheet("background: transparent;");
        scroll->setFixedHeight(34); scroll->setSizePolicy(QSizePolicy::Preferred,QSizePolicy::Fixed);
        tabHost=new QWidget; tabHost->setAutoFillBackground(false); tabs=new QHBoxLayout(tabHost); tabs->setContentsMargins(0,0,0,0); tabs->setSpacing(4);
        tabs->setAlignment(Qt::AlignLeft); scroll->setWidget(tabHost); tabHost->setAutoFillBackground(false); tabScroll=scroll;
        group=new QButtonGroup(this); group->setExclusive(true);
        header->addWidget(scroll); auto plus=makeButton(GlassButton::Plus,"New terminal (Ctrl+Shift+T)",bar); header->addWidget(plus);
        quadButton=makeButton(GlassButton::Workspace,"Split workspace / QUAD",bar); header->addWidget(quadButton);
        auto rail=new Rail(bar); header->addWidget(rail,1);
        statusLabel=new QLabel(bar);statusLabel->setStyleSheet("color:#e0e0e0;font: bold 10px monospace;background:#202020;padding:3px;");statusLabel->hide();header->addWidget(statusLabel);
        rail->setContextMenuPolicy(Qt::CustomContextMenu);
        connect(rail,&QWidget::customContextMenuRequested,this,[this,rail](const QPoint &at){ showMenu(current(),rail->mapToGlobal(at)); });
        auto controls=new ControlCapsule(bar);
        auto controlLayout=new QHBoxLayout(controls); controlLayout->setContentsMargins(4,0,4,0); controlLayout->setSpacing(0);
        auto min=makeButton(GlassButton::Minimize,"Minimize",controls); controlLayout->addWidget(min);
        maxButton=makeButton(GlassButton::Maximize,"Maximize / restore",controls); controlLayout->addWidget(maxButton);
        auto close=makeButton(GlassButton::Close,"Close window",controls); controlLayout->addWidget(close);
        controls->setFixedSize(92,30); titleRow->addWidget(controls);
        root->addWidget(bar);
        auto *body=new QHBoxLayout;body->setContentsMargins(0,0,0,0);body->setSpacing(0);
        auto *shellPlate=new QWidget(this);auto *shellLayout=new QVBoxLayout(shellPlate);shellLayout->setContentsMargins(10,9,10,8);shellLayout->setSpacing(0);
        stack=new QStackedWidget(shellPlate); stack->setFrameShape(QFrame::NoFrame); stack->setAutoFillBackground(false);shellLayout->addWidget(stack,1);
        wave=new EmberWave(shellPlate);wave->setMotion(motionEnabled);wave->setVisible(preferences().value("emberWave",true).toBool());shellLayout->addWidget(wave);
        auto *contentEdge=new EmberContentEdge(shellPlate);contentEdge->show();body->addWidget(shellPlate,3);
        telemetry=new TelemetryPanel(this);body->addWidget(telemetry,2);telemetry->setVisible(preferences().value("telemetryVisible",true).toBool());root->addLayout(body,1);
        surface=new GlassSurface(this); surface->setMotion(motionEnabled); surface->setGeometry(rect()); surface->raise();
        connect(plus,&QAbstractButton::clicked,this,[this]{newTab();});
        connect(quadButton,&QAbstractButton::clicked,this,[this]{quadButton->setChecked(workspaceFor(current())!=nullptr);showSplitMenu();});
        connect(min,&QAbstractButton::clicked,this,[this]{showMinimized();});
        connect(maxButton,&QAbstractButton::clicked,this,[this]{if(isMaximized()) showNormal(); else showMaximized();});
        connect(close,&QAbstractButton::clicked,this,[this]{this->close();});
        shortcut("Ctrl+Shift+T",[this]{newTab();});
        shortcut("Ctrl+Shift+Q",[this]{toggleQuad();});
        shortcut("Ctrl+Shift+D",[this]{splitPane(current(),Qt::Horizontal);});
        shortcut("Ctrl+Shift+E",[this]{splitPane(current(),Qt::Vertical);});
        shortcut("Ctrl+Shift+1",[this]{focusPane(0);}); shortcut("Ctrl+Shift+2",[this]{focusPane(1);});
        shortcut("Ctrl+Shift+3",[this]{focusPane(2);}); shortcut("Ctrl+Shift+4",[this]{focusPane(3);});
        shortcut("Ctrl+Shift+W",[this]{if(auto *t=current()) removeTab(t,false);});
        shortcut("Ctrl+Tab",[this]{cycle(1);}); shortcut("Ctrl+Shift+Tab",[this]{cycle(-1);});
        shortcut("Ctrl+Shift+C",[this]{if(auto *t=current())t->copyClipboard();});
        shortcut("Ctrl+Shift+V",[this]{paste(current());});
        shortcut("Ctrl+Shift+M",[this]{setMotion(!motionEnabled);});
        shortcut("Ctrl+Shift+P",[this]{commandPalette();});
        shortcut("Ctrl+Shift+I",[this]{const bool on=telemetry->isHidden();telemetry->setVisible(on);preferences().setValue("telemetryVisible",on);});
        shortcut("Ctrl+Shift+F",[this]{if(auto *t=current())t->toggleShowSearchBar();});
        shortcut("Shift+F10",[this]{if(auto *t=current())showMenu(t,t->mapToGlobal(QPoint(20,20)));});
        shortcut("Ctrl+Shift+N",[this]{openWindow(current());});
        shortcut("Ctrl+Shift+F9",[this]{applyOpacity(opacityPercent-5);});
        shortcut("Ctrl+Shift+F10",[this]{applyOpacity(opacityPercent+5);});
        shortcut("Ctrl+Shift+=",[this]{if(auto *t=current())t->zoomIn();});
        shortcut("Ctrl+Shift+-",[this]{if(auto *t=current())t->zoomOut();});
        auto prefs=preferences();
        fontPreference=QFontDatabase::systemFont(QFontDatabase::FixedFont); fontPreference.setPointSize(12);
        if(prefs.contains("font"))fontPreference=prefs.value("font").value<QFont>();
        historyPreference=qBound(1000,prefs.value("history",12000).toInt(),100000);
        scrollbarPreference=prefs.value("scrollbar",false).toBool();
        cursorBlinkPreference=prefs.value("cursorBlink",true).toBool();
        options.load(prefs);configureSurface();
        if(!empty)newTab();
        qApp->installEventFilter(this);
        if(startQuad&&!empty)toggleQuad();
    }
    void openConceptTabs(){newTab(false);newTab(false);}
    ~ArgusWindow() override {qApp->removeEventFilter(this);}
protected:
    bool eventFilter(QObject *watched,QEvent *event) override {
        // QTermWidget has a child TerminalDisplay, which consumes mouse events.
        // Restrict the filter to that child, leaving the search bar and other controls alone.
        if(watched==windowHandle() && event->type()==QEvent::Expose) scheduleBlur();
        auto *w=qobject_cast<QWidget*>(watched);
        if(w){if(auto *t=qobject_cast<QTermWidget*>(w);t&&privacy.contains(t)&&event->type()==QEvent::Resize){privacy.value(t)->setGeometry(t->rect());privacy.value(t)->raise();}}
        if(w && (w->inherits("Konsole::TerminalDisplay") || w->inherits("TerminalDisplay"))) {
            QTermWidget *t=nullptr;
            for(QWidget *p=w;p;p=p->parentWidget()) { if((t=qobject_cast<QTermWidget*>(p)))break; }
            if(t && buttons.contains(t)) {
                if(!writable(t)&&(event->type()==QEvent::KeyPress||event->type()==QEvent::KeyRelease||event->type()==QEvent::InputMethod||event->type()==QEvent::Drop||event->type()==QEvent::DragEnter||event->type()==QEvent::DragMove||event->type()==QEvent::Wheel))return true;
                if(!writable(t)&&(event->type()==QEvent::MouseButtonPress||event->type()==QEvent::MouseButtonRelease||event->type()==QEvent::MouseButtonDblClick)&&static_cast<QMouseEvent*>(event)->button()!=Qt::RightButton)return true;
                if(event->type()==QEvent::FocusIn || event->type()==QEvent::MouseButtonPress) markActive(t);
                if(event->type()==QEvent::MouseButtonPress || event->type()==QEvent::MouseButtonRelease || event->type()==QEvent::MouseButtonDblClick) {
                    auto *m=static_cast<QMouseEvent*>(event);
                    if(m->button()==Qt::RightButton && (!writable(t)||!(m->modifiers()&Qt::AltModifier))) {
                        if(event->type()==QEvent::MouseButtonRelease) showMenu(t,m->globalPosition().toPoint(),t->mapFromGlobal(m->globalPosition().toPoint()),true);
                        return true;
                    }
                }
                if(event->type()==QEvent::ContextMenu) {
                    auto *c=static_cast<QContextMenuEvent*>(event);
                    if(c->reason()!=QContextMenuEvent::Mouse)showMenu(t,t->mapToGlobal(QPoint(20,20)));
                    return true;
                }
            }
        }
        return QWidget::eventFilter(watched,event);
    }
    void paintEvent(QPaintEvent *) override {
        QPainter p(this); p.setRenderHint(QPainter::Antialiasing);
        p.setCompositionMode(QPainter::CompositionMode_Source); p.fillRect(rect(),Qt::transparent);
        // Source mode replaces the destination alpha rather than stacking it.
        // QTermWidget 2.4.0 uses the same mode for its default background.
        // Equal RGBA on both areas makes one visually continuous smoked sheet.
        p.fillPath(cutPath(sheetRect(rect()),options.corner),QColor(options.material.red(),options.material.green(),options.material.blue(),sheetAlpha()));
    }
    void resizeEvent(QResizeEvent *e) override {
        QWidget::resizeEvent(e); if(surface){surface->setGeometry(rect());surface->raise();} updateTabWidth(); scheduleBlur();
    }
    void showEvent(QShowEvent *e) override { QWidget::showEvent(e); scheduleBlur(); QTimer::singleShot(750,this,[this]{scheduleBlur();}); QTimer::singleShot(2500,this,[this]{scheduleBlur();}); }
    void changeEvent(QEvent *e) override {
        QWidget::changeEvent(e); if(e->type()==QEvent::ActivationChange){scheduleBlur();if(surface)surface->update();if(wave)wave->update();} if(e->type()==QEvent::WindowStateChange && maxButton) {maxButton->setRestored(isMaximized()); scheduleBlur();}
    }
    void closeEvent(QCloseEvent *e) override {
        if(!closing && stack && stack->count()>0 && QMessageBox::question(this,"ARGUS","Close all terminal sessions? Running jobs may be interrupted.",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes) {e->ignore();return;}
        closing=true; e->accept();
    }
    void mouseMoveEvent(QMouseEvent *e) override {
        auto edges=edgesAt(e->position().toPoint());
        if(edges==(Qt::LeftEdge|Qt::TopEdge)||edges==(Qt::RightEdge|Qt::BottomEdge))setCursor(Qt::SizeFDiagCursor);
        else if(edges==(Qt::RightEdge|Qt::TopEdge)||edges==(Qt::LeftEdge|Qt::BottomEdge))setCursor(Qt::SizeBDiagCursor);
        else if(edges.testFlag(Qt::LeftEdge)||edges.testFlag(Qt::RightEdge))setCursor(Qt::SizeHorCursor);
        else if(edges.testFlag(Qt::TopEdge)||edges.testFlag(Qt::BottomEdge))setCursor(Qt::SizeVerCursor);
        else unsetCursor();
    }
    void mousePressEvent(QMouseEvent *e) override {
        auto edges=edgesAt(e->position().toPoint());
        if(e->button()==Qt::LeftButton && edges && windowHandle()) {windowHandle()->startSystemResize(edges);e->accept();return;}
        QWidget::mousePressEvent(e);
    }
private:
    QString initialDir,schemeOverride,shellProgram;
    QStringList initialCommand;
    int opacityPercent=55;
    bool blurEnabled=true,motionEnabled=true,closing=false,blurPending=false,holdInitial=false;
    QFont fontPreference;
    int historyPreference=12000;
    bool scrollbarPreference=false,cursorBlinkPreference=true;
    int lastBlurStatus=-1;
    int serial=0;
    QLabel *statusLabel=nullptr;QHash<QString,QShortcut*> shortcuts;
    GlassSurface *surface=nullptr; GlassButton *maxButton=nullptr; GlassButton *quadButton=nullptr;
    EmberWave *wave=nullptr; TelemetryPanel *telemetry=nullptr; QStackedWidget *stack=nullptr; QWidget *tabHost=nullptr; QHBoxLayout *tabs=nullptr;
    QButtonGroup *group=nullptr; QScrollArea *tabScroll=nullptr;
    QHash<QTermWidget*,GlassButton*> buttons;
    ControlOptions options; QSet<QTermWidget*> readOnly; QHash<QTermWidget*,QLabel*> privacy;QHash<QTermWidget*,QFile*> recordings;QHash<QTermWidget*,QTimer*> jobWatches;QHash<QTermWidget*,int> paneOpacity;QHash<QTermWidget*,QFont> paneFont;QHash<QTermWidget*,bool> paneMotion;QHash<QTermWidget*,QString> paneSchemes;
    QList<QTermWidget*> sessions; QPointer<QTermWidget> selected; QList<QuadWorkspace*> workspaces;
    GlassButton *makeButton(GlassButton::Kind k,const QString &text,QWidget *parent) {
        auto *b=new GlassButton(k,text,parent); b->setFixedSize(b->sizeHint()); b->setToolTip(text); return b;
    }
    template<class F> void shortcut(const QString &key,F fn) { auto *s=new QShortcut(QKeySequence::fromString(preferences().value("keys/"+key,key).toString(),QKeySequence::PortableText),this);shortcuts.insert(key,s);connect(s,&QShortcut::activated,this,fn); }
    QTermWidget *current() const { return selected.data(); }
    void updateTabWidth() {
        if(!tabScroll||!tabs) return;
        int need=tabs->sizeHint().width(); tabScroll->setFixedWidth(qBound(116,need,qMax(116,width()-190)));
    }
    QuadWorkspace *workspaceFor(QTermWidget *t) const {
        for(auto *w:workspaces)if(w->indexOf(t)>=0)return w;return nullptr;
    }
    void syncSplitTabs(){
        for(auto *t:sessions){auto *w=workspaceFor(t);buttons.value(t)->setVisible(!w||w->first()==t);refreshStatus(t);if(w)w->setPaneMotion(t,motionEnabled&&paneMotion.value(t,true));}
        updateTabWidth();
    }
    void markActive(QTermWidget *t) {
        if(!t||!buttons.contains(t))return;selected=t;auto *w=workspaceFor(t);
        auto *leader=w?qobject_cast<QTermWidget*>(w->first()):t;
        if(leader&&buttons.contains(leader))buttons.value(leader)->setChecked(true);
        if(w)w->active(t);refreshStatus(t);
    }
    void cycle(int d) {if(!sessions.isEmpty()) {int i=(sessions.indexOf(current())+d+sessions.size())%sessions.size();activate(sessions.at(i));}}
    void activate(QTermWidget *t) {
        if(!t||!buttons.contains(t))return;
        auto *w=workspaceFor(t);stack->setCurrentWidget(w?static_cast<QWidget*>(w):static_cast<QWidget*>(t));
        if(quadButton)quadButton->setChecked(w!=nullptr);
        markActive(t);auto *leader=w?qobject_cast<QTermWidget*>(w->first()):t;
        if(leader&&buttons.contains(leader))tabScroll->ensureWidgetVisible(buttons.value(leader),2,0);
        t->setFocus(Qt::OtherFocusReason);if(surface)surface->raise();
    }
    void focusPane(int i){if(auto *w=workspaceFor(current()))activate(qobject_cast<QTermWidget*>(w->term(i)));}
    void leaveQuad(QuadWorkspace *w){
        if(!w)return;auto *keep=current();workspaces.removeAll(w);
        for(int i=0;i<4;++i)if(auto *t=w->release(i))stack->addWidget(t);
        stack->removeWidget(w);w->deleteLater();syncSplitTabs();
        if(workspaces.isEmpty())setMinimumSize(540,280);
        if(keep&&buttons.contains(keep))activate(keep);
    }
    QTermWidget *splitPane(QTermWidget *source,Qt::Orientation orientation,QString cwd={}){
        if(!source||!buttons.contains(source))return nullptr;
        auto *w=workspaceFor(source);
        if(w&&w->count()>=4)return nullptr;
        if(w&&w->isFocused())w->restoreFocus();
        if(!w){w=new QuadWorkspace(stack);w->setMotion(motionEnabled);configureWorkspace(w);workspaces.append(w);stack->addWidget(w);stack->removeWidget(source);w->mountFirst(source);setMinimumSize(720,400);}
        auto *t=newTab(false,source,cwd);stack->removeWidget(t);
        if(!w->split(source,t,orientation)){stack->addWidget(t);activate(t);return nullptr;}
        syncSplitTabs();activate(t);return t;
    }
    void toggleQuad(){
        auto *first=current();if(!first)return;
        if(auto *w=workspaceFor(first)){
            if(w->count()==4){leaveQuad(w);return;}
            // Add only the missing sessions; do not move unrelated tabs.
            while(w->count()<4){auto *source=current();if(!splitPane(source,w->count()%2?Qt::Horizontal:Qt::Vertical))break;}
            return;
        }
        auto *bottom=splitPane(first,Qt::Vertical);if(!bottom)return;
        splitPane(first,Qt::Horizontal);splitPane(bottom,Qt::Horizontal);activate(first);
    }
    QString directoryFor(QTermWidget *t) const {
        if(t) {
            const auto reported=t->workingDirectory();
            const auto proc=QFileInfo(QString("/proc/%1/cwd").arg(t->getShellPID())).symLinkTarget();
            if(!proc.isEmpty()&&QFileInfo(proc).isDir())return proc;
            if(!reported.isEmpty()&&QFileInfo(reported).isDir())return reported;
        }
        return QFileInfo(initialDir).isDir()?initialDir:QDir::homePath();
    }
    void openWindow(QTermWidget *t) {
        const QString cwd=directoryFor(t);
        if(!QProcess::startDetached(QCoreApplication::applicationFilePath(),{"--workdir",cwd},cwd))
            QMessageBox::warning(this,"ARGUS","Could not launch a new window.");
    }
    void setMotion(bool on) {motionEnabled=on;surface->setMotion(on);if(wave)wave->setMotion(on);for(auto *w:workspaces)if(w){w->setMotion(on);configureWorkspace(w);}preferences().setValue("motion",on);}
    void setBlur(bool on) {blurEnabled=on;preferences().setValue("blur",on);scheduleBlur();}
    ControlOptions controlOptions()const{
        auto o=options;o.opacity=opacityPercent;o.blur=blurEnabled;o.motion=motionEnabled;o.font=fontPreference;o.history=historyPreference;o.scrollbar=scrollbarPreference;o.blink=cursorBlinkPreference;o.scheme=schemeOverride;o.shell=shellProgram;return o;
    }
    void configureWorkspace(QuadWorkspace *w){w->configure(options.corner,options.border,options.orbitSeconds,options.glow,options.fps,options.inactive);for(int i=0;i<4;++i)if(auto*t=qobject_cast<QTermWidget*>(w->term(i));t&&paneMotion.contains(t))w->setPaneMotion(t,paneMotion.value(t)&&motionEnabled);}
    void configureSurface(){surface->configure(options.corner,options.border,options.orbitSeconds,options.glow,options.fps,options.inactive);wave->configure(options.fps,options.inactive);telemetry->setForeground(options.foreground);for(auto*w:workspaces)configureWorkspace(w);update();scheduleBlur();}
    QString effectiveScheme(QString requested={}){
        // Resolve the selected base scheme; preserve its ANSI entries, replace only material/text.
        QString path=requested.isEmpty()?schemeOverride:requested;
        if(!QFileInfo(path).isFile()){
            for(const auto &dir:QStringList{QDir::homePath()+"/.local/share/konsole","/usr/share/qtermwidget6/color-schemes","/usr/share/qtermwidget/color-schemes","/usr/share/konsole"}){
                const auto candidate=QDir(dir).filePath(path+".colorscheme");if(QFileInfo(candidate).isFile()){path=candidate;break;}
            }
        }
        QFile in(path);if(!in.open(QIODevice::ReadOnly))return requested.isEmpty()?schemeOverride:requested;
        auto content=QString::fromUtf8(in.readAll());QStringList lines=content.split('\n');QString group;
        for(auto &line:lines){if(line.startsWith('['))group=line.trimmed();if(line.startsWith("Color=")){
            QColor c;if(group=="[Background]"||group=="[BackgroundIntense]"||group=="[BackgroundFaint]")c=options.material;
            else if(options.foreground!=QColor(224,224,224)&&(group=="[Foreground]"||group=="[ForegroundIntense]"||group=="[ForegroundFaint]"))c=options.foreground;
            if(c.isValid())line=QString("Color=%1,%2,%3").arg(c.red()).arg(c.green()).arg(c.blue());
        }}
        const auto folder=QStandardPaths::writableLocation(QStandardPaths::AppDataLocation)+"/schemes";QDir().mkpath(folder);
        // Content-addressed filenames avoid stale QTermWidget scheme cache and collisions across windows.
        auto bytes=lines.join('\n').toUtf8();auto name=folder+"/ARGUS-"+QString::fromLatin1(QCryptographicHash::hash(bytes,QCryptographicHash::Sha256).toHex().left(24))+".colorscheme";
        if(!QFileInfo::exists(name)){QSaveFile f(name);if(!f.open(QIODevice::WriteOnly)||f.write(bytes)!=bytes.size()||!f.commit())return schemeOverride;}
        return name;
    }
    void configureTerm(QTermWidget *t,bool historyChanged=true){if(!t)return;auto f=paneFont.value(t,fontPreference);t->setTerminalFont(f);if(historyChanged)t->setHistorySize(historyPreference);t->setScrollBarPosition(scrollbarPreference?QTermWidgetInterface::ScrollBarRight:QTermWidgetInterface::NoScrollBar);t->setBlinkingCursor(cursorBlinkPreference);t->setConfirmMultilinePaste(options.pasteGuard);t->setKeyboardCursorShape(static_cast<QTermWidget::KeyboardCursorShape>(options.cursor));t->setColorScheme(effectiveScheme(paneSchemes.value(t)));t->setTerminalOpacity(paneOpacity.value(t,opacityPercent)/100.);}
    void applyControl(ControlOptions o){
        if(!QFileInfo(o.shell).isExecutable()||!QFileInfo(o.shell).isFile()){QMessageBox::warning(this,"ARGUS","Shell must be an executable file.");return;}
        if(!QFileInfo(o.scheme).isFile()&&!QTermWidget::availableColorSchemes().contains(o.scheme)){QMessageBox::warning(this,"ARGUS","Color scheme not found.");return;}
        bool historyChanged=historyPreference!=o.history;options=o;fontPreference=o.font;historyPreference=o.history;scrollbarPreference=o.scrollbar;cursorBlinkPreference=o.blink;schemeOverride=o.scheme;shellProgram=o.shell;
        auto p=preferences();options.save(p);p.setValue("font",fontPreference);p.setValue("history",historyPreference);p.setValue("scrollbar",scrollbarPreference);p.setValue("cursorBlink",cursorBlinkPreference);p.setValue("scheme",schemeOverride);p.setValue("shell",shellProgram);
        setBlur(o.blur);setMotion(o.motion);applyOpacity(o.opacity);configureSurface();for(auto*t:sessions)configureTerm(t,historyChanged);
    }
    void controlCenter(){ControlDialog d(controlOptions(),QTermWidget::availableColorSchemes(),this);if(d.exec()==QDialog::Accepted)applyControl(d.result);}
    void commandPalette(){QStringList actions={"Preferences","Split right","Split down","New tab","Find","Toggle orbit","Open directory","System monitor","Command snippets","SSH manager","Quick text"};bool ok=false;auto choice=QInputDialog::getItem(this,"ARGUS // Command palette","Search or choose action",actions,0,true,&ok);if(!ok)return;auto*t=current();if(choice==actions[0])controlCenter();else if(choice==actions[1])splitPane(t,Qt::Horizontal);else if(choice==actions[2])splitPane(t,Qt::Vertical);else if(choice==actions[3])newTab();else if(choice==actions[4]&&t)t->toggleShowSearchBar();else if(choice==actions[5])setMotion(!motionEnabled);else if(choice==actions[6])openDirectory(t);else if(choice==actions[7])monitor(t);else if(choice==actions[8])snippets(t);else if(choice==actions[9])ssh(t);else if(choice==actions[10])textAction(t,"Quick text","Insert text (no automatic Enter)");}
    void shortcutEditor(){QDialog d(this);d.setWindowTitle("ARGUS // Keyboard shortcuts");auto*l=new QVBoxLayout(&d);auto*scroll=new QScrollArea;scroll->setWidgetResizable(true);auto*body=new QWidget;auto*f=new QFormLayout(body);QHash<QString,QKeySequenceEdit*> editors;auto keys=shortcuts.keys();keys.sort();for(auto&key:keys){auto*e=new QKeySequenceEdit(shortcuts.value(key)->key());editors.insert(key,e);f->addRow(key,e);}scroll->setWidget(body);l->addWidget(scroll);auto*b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.resize(530,480);if(d.exec()!=QDialog::Accepted)return;QSet<QString> used;for(auto*e:editors){auto key=e->keySequence().toString(QKeySequence::PortableText);if(!key.isEmpty()&&used.contains(key)){QMessageBox::warning(this,"ARGUS","Duplicate shortcut; no changes applied.");return;}if(!key.isEmpty())used.insert(key);}auto p=preferences();for(auto it=editors.begin();it!=editors.end();++it){auto key=it.value()->keySequence();shortcuts.value(it.key())->setKey(key);p.setValue("keys/"+it.key(),key.toString(QKeySequence::PortableText));}}
    void editAnsi(){QFile base(effectiveScheme());if(!base.open(QIODevice::ReadOnly)){QMessageBox::warning(this,"ARGUS","Choose an existing .colorscheme file in Preferences first.");return;}QStringList lines=QString::fromUtf8(base.readAll()).split('\n');QString group;QStringList groups;QHash<QString,int> indexes;QHash<QString,QColor> colors;for(int i=0;i<lines.size();++i){auto line=lines[i].trimmed();if(line.startsWith('['))group=line;if(group.startsWith("[Color")&&line.startsWith("Color=")){auto rgb=line.mid(6).split(',');if(rgb.size()==3){groups<<group;indexes.insert(group,i);colors.insert(group,QColor(rgb[0].toInt(),rgb[1].toInt(),rgb[2].toInt()));}}}if(groups.isEmpty())return;QDialog d(this);d.setWindowTitle("ARGUS // ANSI palette");auto*l=new QVBoxLayout(&d);auto*scroll=new QScrollArea;auto*body=new QWidget;auto*f=new QFormLayout(body);for(const auto&g:groups){auto*b=new QPushButton(colors.value(g).name());b->setStyleSheet("color:"+colors.value(g).name());f->addRow(g,b);connect(b,&QPushButton::clicked,&d,[&colors,g,b,&d]{auto c=QColorDialog::getColor(colors.value(g),&d);if(c.isValid()){colors[g]=c;b->setText(c.name());b->setStyleSheet("color:"+c.name());}});}scroll->setWidget(body);scroll->setWidgetResizable(true);l->addWidget(scroll);auto*buttons=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);l->addWidget(buttons);connect(buttons,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(buttons,&QDialogButtonBox::rejected,&d,&QDialog::reject);d.resize(480,500);if(d.exec()!=QDialog::Accepted)return;for(const auto&g:groups){auto c=colors.value(g);lines[indexes.value(g)]=QString("Color=%1,%2,%3").arg(c.red()).arg(c.green()).arg(c.blue());}auto path=QFileDialog::getSaveFileName(this,"Save new ANSI scheme",QDir::homePath()+"/ARGUS-custom.colorscheme","Color scheme (*.colorscheme)");if(path.isEmpty())return;QSaveFile out(path);auto bytes=lines.join('\n').toUtf8();if(!out.open(QIODevice::WriteOnly)||out.write(bytes)!=bytes.size()||!out.commit()){QMessageBox::warning(this,"ARGUS","Cannot save color scheme.");return;}auto o=controlOptions();o.scheme=path;applyControl(o);}

    void preset(QString name){auto o=controlOptions();if(name=="GHOST"){o.opacity=40;o.glow=35;o.motion=true;}else if(name=="STEALTH"){o.opacity=100;o.motion=false;o.glow=0;o.blur=false;}else if(name=="ORBIT SILVER"){o.opacity=65;o.motion=true;o.glow=100;o.blur=true;}else{o.opacity=55;o.motion=true;o.glow=65;o.blur=true;}applyControl(o);}
    void performance(QString name){auto o=controlOptions();o.fps=name=="ECO"?30:name=="Ultra"?64:60;o.inactive=name=="Ultra";o.glow=name=="ECO"?35:100;applyControl(o);}
    void profileFile(bool save){
        auto path=save?QFileDialog::getSaveFileName(this,"Export appearance profile",QDir::homePath()+"/argus-profile.ini","INI (*.ini)"):QFileDialog::getOpenFileName(this,"Import appearance profile",QDir::homePath(),"INI (*.ini)");if(path.isEmpty())return;
        QTemporaryFile temp; if(save&&!temp.open()){QMessageBox::warning(this,"ARGUS","Cannot create temporary profile.");return;}if(save)temp.close();
        QSettings p(save?temp.fileName():path,QSettings::IniFormat);auto o=controlOptions();if(save){o.save(p);p.setValue("opacity",o.opacity);p.setValue("history",o.history);p.setValue("blur",o.blur);p.setValue("motion",o.motion);p.setValue("font",o.font);p.setValue("scrollbar",o.scrollbar);p.setValue("blink",o.blink);p.sync();QFile src(temp.fileName());QSaveFile out(path);if(p.status()!=QSettings::NoError||!src.open(QIODevice::ReadOnly)||!out.open(QIODevice::WriteOnly)){QMessageBox::warning(this,"ARGUS","Could not save profile.");return;}auto bytes=src.readAll();if(out.write(bytes)!=bytes.size()||!out.commit())QMessageBox::warning(this,"ARGUS","Could not save profile.");}else{if(QFileInfo(path).size()>65536){QMessageBox::warning(this,"ARGUS","Profile too large.");return;}o.load(p);o.opacity=qBound(40,p.value("opacity",o.opacity).toInt(),100);o.history=qBound(1000,p.value("history",o.history).toInt(),100000);o.blur=p.value("blur",o.blur).toBool();o.motion=p.value("motion",o.motion).toBool();o.font=p.value("font",o.font).value<QFont>();o.scrollbar=p.value("scrollbar",o.scrollbar).toBool();o.blink=p.value("blink",o.blink).toBool();applyControl(o);}
    }
    bool writable(QTermWidget*t)const{return t&&buttons.contains(t)&&!readOnly.contains(t)&&!privacy.contains(t);}
    void paste(QTermWidget*t){if(writable(t))t->pasteClipboard();}
    void send(QTermWidget*t,QString text){if(writable(t)&&!text.isEmpty())t->sendText(text);}
    void textAction(QTermWidget*t,QString title,QString prompt,QString initial={}){if(!writable(t))return;QPointer<QTermWidget> guard(t);bool ok=false;auto text=QInputDialog::getMultiLineText(this,title,prompt,initial,&ok);if(ok&&!text.isEmpty()){if(text.contains('\n')||text.contains('\r')){if(QMessageBox::question(this,"ARGUS","This text contains line breaks and may execute commands. Continue?",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes)return;}if(guard)send(guard,text);}}
    void broadcast(QTermWidget*t){auto*w=workspaceFor(t);if(!w)return;QDialog d(this);d.setWindowTitle("ARGUS // Broadcast text");auto*l=new QVBoxLayout(&d);l->addWidget(new QLabel("Choose recipient panes. Text is inserted without adding Enter. Existing shell input may still execute if you include line breaks."));QList<QPair<QPointer<QTermWidget>,QCheckBox*>> recipients;for(int i=0;i<4;++i){auto*x=qobject_cast<QTermWidget*>(w->term(i));if(!writable(x))continue;auto*c=new QCheckBox(QString("Pane %1 — %2").arg(i+1).arg(directoryFor(x)));l->addWidget(c);recipients.append({QPointer<QTermWidget>(x),c});}auto*edit=new QPlainTextEdit;l->addWidget(edit);auto*b=new QDialogButtonBox(QDialogButtonBox::Ok|QDialogButtonBox::Cancel);l->addWidget(b);connect(b,&QDialogButtonBox::accepted,&d,&QDialog::accept);connect(b,&QDialogButtonBox::rejected,&d,&QDialog::reject);if(d.exec()!=QDialog::Accepted)return;int count=0;for(auto&r:recipients)if(r.first&&r.second->isChecked())++count;if(!count||edit->toPlainText().isEmpty())return;if(QMessageBox::question(this,"ARGUS",QString("Send text to %1 selected sessions?\n%2").arg(count).arg(edit->toPlainText().left(300)),QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes)return;for(auto&r:recipients)if(r.first&&r.second->isChecked())send(r.first,edit->toPlainText());}
    void record(QTermWidget*t){if(!t)return;QPointer<QTermWidget> guard(t);if(recordings.contains(t)){auto*f=recordings.take(t);f->close();f->deleteLater();refreshStatus(t);return;}if(QMessageBox::question(this,"ARGUS","Record received terminal output? It may contain secrets and escape sequences. Input is not separately logged. Never replay an untrusted raw log in a terminal.",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes)return;auto path=QFileDialog::getSaveFileName(this,"New output recording",QDir::homePath()+"/argus-session.log");if(path.isEmpty()||!guard)return;auto*f=new QFile(path,t);if(!f->open(QIODevice::WriteOnly|QIODevice::NewOnly)||!f->setPermissions(QFileDevice::ReadOwner|QFileDevice::WriteOwner)){f->close();f->deleteLater();QMessageBox::warning(this,"ARGUS","Could not create a new private log (existing files are not overwritten).");return;}recordings.insert(t,f);refreshStatus(t);}
    void refreshStatus(QTermWidget*t){if(!t||!buttons.contains(t))return;QStringList flags;if(readOnly.contains(t))flags<<"INPUT LOCK";if(privacy.contains(t))flags<<"HIDDEN";if(recordings.contains(t))flags<<"REC";if(auto*w=workspaceFor(t))w->setStatus(t,flags.join(" / "));buttons.value(t)->setToolTip(flags.isEmpty()?"Activate terminal; right click for menu":flags.join(" / "));if(statusLabel){QStringList indicators;if(!recordings.isEmpty())indicators<<QString("REC %1").arg(recordings.size());if(current()&&readOnly.contains(current()))indicators<<"LOCK";if(current()&&privacy.contains(current()))indicators<<"HIDDEN";statusLabel->setText(indicators.join(" / "));statusLabel->setVisible(!indicators.isEmpty());}}
    void togglePrivacy(QTermWidget*t){if(!t)return;if(auto*previous=privacy.take(t)){previous->deleteLater();t->setFocus();}else{auto*l=new QLabel("ARGUS // PRIVACY\nContent hidden locally — not screen-capture protection",t);l->setAlignment(Qt::AlignCenter);l->setWordWrap(true);l->setStyleSheet("background:#080808;color:#cccccc;");l->setGeometry(t->rect());l->show();l->raise();l->setContextMenuPolicy(Qt::CustomContextMenu);connect(l,&QWidget::customContextMenuRequested,this,[this,t,l](QPoint p){showMenu(t,l->mapToGlobal(p));});privacy.insert(t,l);}refreshStatus(t);}
    void snippets(QTermWidget*t){QPointer<QTermWidget> guard(t);auto p=preferences();auto list=p.value("snippets").toStringList();QStringList actions={"Add snippet...","Remove snippet..."};actions+=list;bool ok=false;auto choice=QInputDialog::getItem(this,"ARGUS // Snippets","Saved text (no automatic execution)",actions,0,false,&ok);if(!ok)return;if(choice==actions[0]){auto text=QInputDialog::getMultiLineText(this,"Add snippet","Text (do not save passwords)",{},&ok);if(ok&&!text.isEmpty()){list.append(text);p.setValue("snippets",list);}}else if(choice==actions[1]){if(list.isEmpty())return;auto text=QInputDialog::getItem(this,"Remove snippet","Text",list,0,false,&ok);if(ok){list.removeOne(text);p.setValue("snippets",list);}}else if(guard)textAction(guard,"Insert snippet","Review before inserting",choice);}
    void ssh(QTermWidget*t){if(!writable(t))return;QPointer<QTermWidget> guard(t);auto p=preferences();auto hosts=p.value("sshHosts").toStringList();QStringList items={"Add host...","Remove host..."};items+=hosts;bool ok=false;auto host=QInputDialog::getItem(this,"ARGUS // SSH","Host or user@host (no stored passwords)",items,0,false,&ok);if(!ok)return;if(host==items[0]){host=QInputDialog::getText(this,"SSH host","Host or user@host",QLineEdit::Normal,{},&ok);if(ok&&QRegularExpression("^[A-Za-z0-9_][A-Za-z0-9_.@-]{0,254}$").match(host).hasMatch()){hosts.append(host);hosts.removeDuplicates();p.setValue("sshHosts",hosts);}return;}if(host==items[1]){if(hosts.isEmpty())return;host=QInputDialog::getItem(this,"Remove host","Host",hosts,0,false,&ok);if(ok){hosts.removeOne(host);p.setValue("sshHosts",hosts);}return;}if(guard&&QRegularExpression("^[A-Za-z0-9_][A-Za-z0-9_.@-]{0,254}$").match(host).hasMatch())textAction(guard,"SSH","Review connection command; press Enter in terminal to connect","ssh -- "+host);}
    void monitor(QTermWidget*t){auto pid=t?t->getShellPID():0;auto foreground=t?t->getForegroundProcessId():0;QString mem;QFile f("/proc/meminfo");if(f.open(QIODevice::ReadOnly)){for(auto&line:QString::fromUtf8(f.readAll()).split('\n'))if(line.startsWith("MemTotal:")||line.startsWith("MemAvailable:"))mem+=line+'\n';}QFile load("/proc/loadavg");QString avg;if(load.open(QIODevice::ReadOnly))avg=QString::fromUtf8(load.readAll()).trimmed();QMessageBox::information(this,"ARGUS // System monitor",QString("Sessions: %1\nShell PID: %2\nForeground PID: %3\nLoad average: %4\n%5").arg(sessions.size()).arg(pid).arg(foreground).arg(avg,mem));}
    void openDirectory(QTermWidget*t){QDesktopServices::openUrl(QUrl::fromLocalFile(directoryFor(t)));}
    void openSelection(QTermWidget*t){if(!t)return;auto value=t->selectedText().trimmed();if(value.isEmpty())return;QUrl u(value);if(u.scheme()=="https"||u.scheme()=="http"){QDesktopServices::openUrl(u);return;}auto p=QDir(directoryFor(t)).absoluteFilePath(value);if(QFileInfo::exists(p)&&QMessageBox::question(this,"ARGUS","Open local path?\n"+p,QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)==QMessageBox::Yes)QDesktopServices::openUrl(QUrl::fromLocalFile(p));}
    QJsonObject describe(QTermWidget*t){if(auto*w=workspaceFor(t))return w->layoutDescription([this](QWidget*x){return directoryFor(qobject_cast<QTermWidget*>(x));});return {{"dir",directoryFor(t)},{"shape",0}};}
    static int layoutLeaves(const QJsonObject&o,int depth=0){if(depth>4)return 99;if(o.contains("dir")&&o.value("dir").isString())return 1;if(o.value("orientation")=="right"||o.value("orientation")=="down")return layoutLeaves(o.value("a").toObject(),depth+1)+layoutLeaves(o.value("b").toObject(),depth+1);return 99;}
    void buildLayout(QTermWidget*t,const QJsonObject&o){if(!t)return;if(o.contains("dir")){if(auto*w=workspaceFor(t))w->shape(t,o.value("shape").toInt());return;}auto a=o.value("a").toObject(),b=o.value("b").toObject();auto*other=splitPane(t,o.value("orientation")=="right"?Qt::Horizontal:Qt::Vertical,firstDirectory(b));if(!other)return;if(auto*w=workspaceFor(t))w->setRatio(t,other,o.value("ratio").toDouble(.5));buildLayout(t,a);buildLayout(other,b);}
    QString firstDirectory(QJsonObject o){for(int i=0;i<5&&!o.contains("dir");++i)o=o.value("a").toObject();auto p=o.value("dir").toString();return QFileInfo(p).isDir()?p:QDir::homePath();}
    void workspaceFile(bool save,QTermWidget*t){QPointer<QTermWidget> guard(t);auto path=save?QFileDialog::getSaveFileName(this,"Save workspace layout",QDir::homePath()+"/argus-workspace.json","JSON (*.json)"):QFileDialog::getOpenFileName(this,"Restore workspace layout",QDir::homePath(),"JSON (*.json)");if(path.isEmpty())return;if(save){if(!guard)return;QSaveFile f(path);auto bytes=QJsonDocument(describe(t)).toJson();if(!f.open(QIODevice::WriteOnly)||f.write(bytes)!=bytes.size()||!f.commit())QMessageBox::warning(this,"ARGUS","Cannot save workspace.");return;}QFile f(path);if(!f.open(QIODevice::ReadOnly)||f.size()>65536)return;auto o=QJsonDocument::fromJson(f.readAll()).object();int n=layoutLeaves(o);if(n<1||n>4){QMessageBox::warning(this,"ARGUS","Invalid layout (1–4 panes).");return;}auto*x=newTab(true,nullptr,firstDirectory(o));buildLayout(x,o);activate(x);}
    void layoutPreset(QString name){auto*t=newTab();if(name=="Single")return;if(name=="Dual Vertical"){splitPane(t,Qt::Horizontal);return;}if(name=="Dual Horizontal"){splitPane(t,Qt::Vertical);return;}if(name=="QUAD"){toggleQuad();return;}auto*right=splitPane(t,Qt::Horizontal);splitPane(name=="Triple Left"?right:t,Qt::Vertical);activate(t);}

    void showSplitMenu(){
        QPointer<QTermWidget> t(current());if(!t)return;
        auto *menu=new EmberMenu(this);menu->setAttribute(Qt::WA_DeleteOnClose);
        connect(menu,&QMenu::aboutToHide,menu,&QObject::deleteLater);
        menu->setStyleSheet("QMenu{background:#101010;color:#dedede;border:1px solid #a44900;padding:4px;} QMenu::item{padding:5px 20px;} QMenu::item:selected{background:#472006;color:#ffbd76;} QMenu::item:disabled{color:#676767;}");
        auto *w=workspaceFor(t.data());bool canSplit=!w||w->count()<4;
        auto *right=menu->addAction("Split right   Ctrl+Shift+D");right->setEnabled(canSplit);
        connect(right,&QAction::triggered,this,[this,t]{if(t)splitPane(t.data(),Qt::Horizontal);});
        auto *down=menu->addAction("Split down   Ctrl+Shift+E");down->setEnabled(canSplit);
        connect(down,&QAction::triggered,this,[this,t]{if(t)splitPane(t.data(),Qt::Vertical);});
        auto *preset=menu->addAction("QUAD preset / return to tabs   Ctrl+Shift+Q");
        connect(preset,&QAction::triggered,this,[this,t]{if(t){activate(t.data());toggleQuad();}});
        if(w){auto *close=menu->addAction("Close active split   Ctrl+Shift+W");connect(close,&QAction::triggered,this,[this,t]{if(t)removeTab(t.data(),false);});}
        menu->popup(quadButton->mapToGlobal(QPoint(0,quadButton->height())));
    }
    void showMenu(QTermWidget *t,const QPoint &global,const QPoint &local=QPoint(),bool terminalPoint=false) {
        auto *menu=new EmberMenu(this);
        menu->setAttribute(Qt::WA_DeleteOnClose);
        connect(menu,&QMenu::aboutToHide,menu,&QObject::deleteLater);
        menu->setStyleSheet("QMenu{background:#101010;color:#dedede;border:1px solid #a44900;padding:4px;} QMenu::item{padding:5px 25px 5px 16px;} QMenu::item:selected{background:#472006;color:#ffbd76;} QMenu::item:disabled{color:#676767;} QMenu::separator{height:1px;background:#383838;margin:4px 8px;}");
        auto add=[&](QMenu *m,const QString &label,auto fn){auto *a=m->addAction(label);connect(a,&QAction::triggered,this,fn);return a;};
        QPointer<QTermWidget> term(t);
        if(t) {
            if(terminalPoint&&!privacy.contains(t)){const auto links=t->filterActions(local);if(!links.isEmpty()){menu->addActions(links);menu->addSeparator();}}
            auto *copy=add(menu,"Copy   Ctrl+Shift+C",[term]{if(term)term->copyClipboard();});copy->setEnabled(!t->selectedText().isEmpty());
            auto *pasteAction=add(menu,"Paste   Ctrl+Shift+V",[this,term]{paste(term.data());});pasteAction->setEnabled(writable(t)&&!QApplication::clipboard()->text().isEmpty());
            add(menu,"Find   Ctrl+Shift+F",[term]{if(term)term->toggleShowSearchBar();});
            add(menu,"Copy working directory",[this,term]{if(term)QApplication::clipboard()->setText(directoryFor(term.data()));});
            add(menu,"Save terminal output...",[this,term]{if(!term)return;const auto path=QFileDialog::getSaveFileName(this,"Save terminal output",directoryFor(term.data())+"/argus-output.txt");if(path.isEmpty()||!term)return;QSaveFile file(path);if(!file.open(QIODevice::WriteOnly)){QMessageBox::warning(this,"ARGUS",file.errorString());return;}term->saveHistory(&file);if(!file.commit())QMessageBox::warning(this,"ARGUS",file.errorString());});
            add(menu,"Clear terminal and scrollback...",[this,term]{if(term&&QMessageBox::question(this,"ARGUS","Clear terminal output and scrollback?",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)==QMessageBox::Yes&&term)term->clear();});
            menu->addSeparator();
        }
        add(menu,"New tab   Ctrl+Shift+T",[this]{newTab();});
        auto *layout=EmberMenu::sub(menu,"Split / Workspace");
        auto *w=workspaceFor(t);bool canSplit=t&&(!w||w->count()<4);
        add(layout,"Split right   Ctrl+Shift+D",[this,term]{if(term)splitPane(term.data(),Qt::Horizontal);})->setEnabled(canSplit);
        add(layout,"Split down   Ctrl+Shift+E",[this,term]{if(term)splitPane(term.data(),Qt::Vertical);})->setEnabled(canSplit);
        add(layout,"QUAD preset / return to tabs   Ctrl+Shift+Q",[this,term]{if(term){activate(term.data());toggleQuad();}});
        if(w){add(layout,"Reset pane sizes",[this,term]{if(auto *x=workspaceFor(term.data()))x->reset();});
            add(layout,"Separate panes into tabs (keep sessions)",[this,term]{if(auto *x=workspaceFor(term.data()))leaveQuad(x);});
            auto *shapes=EmberMenu::sub(layout,"Pane shape");for(int i=0;i<4;++i)add(shapes,PaneFrame::name(i),[this,term,i]{if(auto *x=workspaceFor(term.data()))x->shape(term.data(),i);});}

        add(menu,"New window here   Ctrl+Shift+N",[this,term]{openWindow(term.data());});
        if(t)add(menu,w?"Close split   Ctrl+Shift+W":"Close tab   Ctrl+Shift+W",[this,term]{if(term)removeTab(term.data(),false);});
        menu->addSeparator();
        if(t){auto *session=EmberMenu::sub(menu,"Session management");
            add(session,"Open working directory",[this,term]{if(term)openDirectory(term);});
            add(session,"Open selected URL / path",[this,term]{if(term)openSelection(term);});
            add(session,"Command history (shell history)",[this,term]{if(term)textAction(term,"Command history","Review; then press Enter in the shell","history");});
            add(session,"Command snippets...",[this,term]{if(term)snippets(term);});
            add(session,"SSH manager...",[this,term]{if(term)ssh(term);});
            add(session,recordings.contains(t)?"Stop output recording":"Start output recording...",[this,term]{if(term)record(term);});
            add(session,readOnly.contains(t)?"Unlock input":"Lock input (read only)",[this,term]{if(term){if(readOnly.contains(term))readOnly.remove(term);else readOnly.insert(term);refreshStatus(term);}});
            add(session,privacy.contains(t)?"Reveal content":"Privacy mode (hide content)",[this,term]{if(term)togglePrivacy(term);});
            add(session,"System monitor...",[this,term]{if(term)monitor(term);});
            add(session,"Toggle particle wave footer",[this]{const bool on=wave->isHidden();wave->setVisible(on);preferences().setValue("emberWave",on);});
            add(session,"Toggle live system panel",[this]{const bool on=telemetry->isHidden();telemetry->setVisible(on);preferences().setValue("telemetryVisible",on);});
            add(session,"Quick command...",[this,term]{if(term)textAction(term,"Quick command","Insert command or text (no automatic Enter)");});
            add(session,"Scroll to end",[term]{if(term)term->scrollToEnd();});
            add(session,"Copy all available output",[this,term]{if(term)copyAllOutput(term);});
            add(session,jobWatches.contains(t)?"Cancel job notification":"Notify when foreground job returns",[this,term]{if(term)notifyJob(term);});
            add(layout,"Detach live session to new window",[this,term]{if(term)detachPane(term);});
            auto*appearance=EmberMenu::sub(layout,"Active pane appearance");add(appearance,"Opacity...",[this,term]{if(term)paneAppearance(term);});add(appearance,"Font...",[this,term]{if(term)paneFontDialog(term);});add(appearance,"ANSI color scheme...",[this,term]{if(term)paneSchemeDialog(term);});add(appearance,"Use global appearance",[this,term]{if(term)resetPaneAppearance(term);});if(w)add(appearance,"Toggle pane reflection",[this,term]{if(term)if(auto*x=workspaceFor(term)){bool on=!paneMotion.value(term,true);paneMotion[term]=on;x->setPaneMotion(term,on&&motionEnabled);}});
            auto*merge=EmberMenu::sub(layout,"Merge existing single tab");for(auto*x:sessions)if(x!=t&&!workspaceFor(x)){QPointer<QTermWidget> target(x);auto*choice=EmberMenu::sub(merge,QString("%1 — %2").arg(sessions.indexOf(x)+1).arg(directoryFor(x)));add(choice,"Right",[this,term,target]{if(term&&target)mergePane(term,target,Qt::Horizontal);});add(choice,"Down",[this,term,target]{if(term&&target)mergePane(term,target,Qt::Vertical);});}merge->setEnabled(!merge->isEmpty()&&canSplit);
            if(w){add(layout,w->isFocused()?"Restore all panes":"Maximize active pane",[this,term]{if(auto*x=workspaceFor(term))x->focusOnly(term);});
                add(layout,w->isLocked()?"Unlock separators":"Lock separators",[this,term]{if(auto*x=workspaceFor(term))x->lock(!x->isLocked());});
                auto*swap=EmberMenu::sub(layout,"Swap pane with");for(int i=0;i<4;++i)if(auto*other=qobject_cast<QTermWidget*>(w->term(i));other&&other!=t){QPointer<QTermWidget> target(other);add(swap,QString("Pane %1").arg(i+1),[this,term,target]{if(term&&target)if(auto*x=workspaceFor(term)){x->swapPanes(term,target);syncSplitTabs();activate(term);}});}
                add(session,"Broadcast text to selected panes...",[this,term]{if(term)broadcast(term);});}
            add(layout,"Save workspace layout...",[this,term]{if(term)workspaceFile(true,term);});}
        add(layout,"Restore workspace layout (new sessions)...",[this]{workspaceFile(false,current());});
        auto*layouts=EmberMenu::sub(layout,"New layout");for(const QString&name:QStringList{"Single","Dual Vertical","Dual Horizontal","Triple Left","Triple Right","QUAD"})add(layouts,name,[this,name]{layoutPreset(name);});
        auto*profiles=EmberMenu::sub(menu,"Profiles / performance");for(const QString&name:QStringList{"GHOST","BLACK VELVET","ORBIT SILVER","STEALTH"})add(profiles,name,[this,name]{preset(name);});
        profiles->addSeparator();for(const QString&name:QStringList{"ECO","Balanced","Ultra"})add(profiles,name,[this,name]{performance(name);});
        add(profiles,"Export appearance profile...",[this]{profileFile(true);});add(profiles,"Import appearance profile...",[this]{profileFile(false);});
        auto *settings=EmberMenu::sub(menu,"Settings / Appearance");
        add(settings,QString("Glass opacity: %1%...").arg(opacityPercent),[this]{bool ok=false;int n=QInputDialog::getInt(this,"ARGUS / Glass","Opacity (%)",opacityPercent,40,100,1,&ok);if(ok)applyOpacity(n);});
        add(settings,"Reset glass opacity to 55%",[this]{applyOpacity(55);});
        auto toggle=[&](const QString &label,bool value,auto fn){auto *a=settings->addAction(label);a->setCheckable(true);a->setChecked(value);connect(a,&QAction::toggled,this,fn);};
        toggle("Compositor blur",blurEnabled,[this](bool v){setBlur(v);});
        toggle("Animated reflection",motionEnabled,[this](bool v){setMotion(v);});
        toggle("Scroll bar",scrollbarPreference,[this](bool v){scrollbarPreference=v;preferences().setValue("scrollbar",v);for(auto *x:buttons.keys())x->setScrollBarPosition(v?QTermWidgetInterface::ScrollBarRight:QTermWidgetInterface::NoScrollBar);});
        toggle("Blinking cursor",cursorBlinkPreference,[this](bool v){cursorBlinkPreference=v;preferences().setValue("cursorBlink",v);for(auto *x:buttons.keys())x->setBlinkingCursor(v);});
        add(settings,"Font...",[this]{bool ok=false;QFont base=current()?current()->getTerminalFont():QFontDatabase::systemFont(QFontDatabase::FixedFont);auto f=QFontDialog::getFont(&ok,base,this,"ARGUS / Font",QFontDialog::MonospacedFonts);if(ok){fontPreference=f;preferences().setValue("font",f);for(auto *x:buttons.keys())x->setTerminalFont(f);}});
        add(settings,"Scrollback size...",[this]{bool ok=false;int v=QInputDialog::getInt(this,"ARGUS / History","Maximum lines (reducing may discard history)",historyPreference,1000,100000,1000,&ok);if(ok){historyPreference=v;preferences().setValue("history",v);for(auto *x:buttons.keys())x->setHistorySize(v);}});
        if(t){add(settings,"Zoom in",[term]{if(term)term->zoomIn();});add(settings,"Zoom out",[term]{if(term)term->zoomOut();});}
        add(menu,"Command palette...   Ctrl+Shift+P",[this]{commandPalette();});
        add(menu,"ARGUS Preferences / Control Center...",[this]{controlCenter();});
        add(settings,"Edit ANSI palette...",[this]{editAnsi();});add(settings,"Keyboard shortcuts...",[this]{shortcutEditor();});
        add(menu,"About ARGUS",[this]{QMessageBox::information(this,"ARGUS","ARGUS OS REV21 EMBER / ARGUS 0.6.5\nQt 6 + QTermWidget\nAlt+right-click passes mouse events to terminal applications.");});
        menu->popup(global);
    }
    QTermWidget *newTab(bool select=true,QTermWidget *source=nullptr,QString cwd={}) {
        if(cwd.isEmpty())cwd=directoryFor(source?source:current());
        auto *t=new QTermWidget(0,stack);
        if(serial==0 && !initialCommand.isEmpty()) { t->setShellProgram(initialCommand.first()); t->setArgs(initialCommand.mid(1)); }
        else t->setShellProgram(shellProgram);
        t->setWorkingDirectory(cwd); t->setHistorySize(historyPreference); t->setAutoClose(!(serial==0 && holdInitial && !initialCommand.isEmpty()));
        t->setScrollBarPosition(scrollbarPreference?QTermWidgetInterface::ScrollBarRight:QTermWidgetInterface::NoScrollBar); t->setConfirmMultilinePaste(options.pasteGuard);
        auto env=QProcessEnvironment::systemEnvironment(); env.insert("TERM","xterm-256color"); env.insert("COLORTERM","truecolor"); t->setEnvironment(env.toStringList());
        QFont font=QFontDatabase::systemFont(QFontDatabase::FixedFont); font.setPointSize(12); t->setTerminalFont(fontPreference.family().isEmpty()?font:fontPreference);
        t->setAutoFillBackground(false);
        if(!schemeOverride.isEmpty())t->setColorScheme(effectiveScheme());
        // Source composition in the terminal replaces, rather than adds to,
        // the parent's identical alpha. Do not set windowOpacity: text stays sharp.
        t->setTerminalOpacity(sheetAlpha()/255.0);
        t->setTerminalSizeHint(false);
        t->setKeyboardCursorShape(static_cast<QTermWidget::KeyboardCursorShape>(options.cursor)); t->setBlinkingCursor(cursorBlinkPreference);
        attachSession(t,select);t->startShellProgram();return t;
    }
    void attachSession(QTermWidget*t,bool select=true){
        stack->addWidget(t); ++serial;
        auto *b=new GlassButton(GlassButton::Tab,serial==1?"SHELL":serial==2?"ANALYSIS":serial==3?"OPS":QString("SHELL %1").arg(serial,2,10,QChar('0')),tabHost);
        b->setFixedSize(b->sizeHint()); b->setToolTip("Activate terminal; right click for menu; middle click to close");b->setCloseAction([this,t]{if(buttons.contains(t))removeTab(t,false);}); b->setContextMenuPolicy(Qt::CustomContextMenu);
        tabs->addWidget(b); group->addButton(b); buttons.insert(t,b); sessions.append(t);
        connect(b,&QAbstractButton::clicked,this,[this,t]{auto *w=workspaceFor(t);if(w&&workspaceFor(current())==w)activate(current());else activate(t);});
        connect(b,&QWidget::customContextMenuRequested,this,[this,t,b](const QPoint& at){showMenu(t,b->mapToGlobal(at));});
        connect(t,&QTermWidget::finished,this,[this,t]{QTimer::singleShot(0,this,[this,t]{if(!closing&&buttons.contains(t))removeTab(t,true);});});
        connect(t,&QTermWidget::receivedData,this,[this,t](const QString &text){if(auto*f=recordings.value(t)){auto data=text.toUtf8();if(f->write(data)!=data.size()||!f->flush()){recordings.remove(t);f->close();f->deleteLater();refreshStatus(t);qWarning("ARGUS: recording stopped (write error)");}}});
        updateTabWidth(); if(select)activate(t);
    }
    void stopWatch(QTermWidget*t){if(auto*timer=jobWatches.take(t)){timer->stop();timer->deleteLater();}}
    void notifyJob(QTermWidget*t){if(!t)return;if(jobWatches.contains(t)){stopWatch(t);return;}int shell=t->getShellPID();int pid=t->getForegroundProcessId();if(pid<=0||pid==shell){QMessageBox::information(this,"ARGUS","Start a foreground job first, then enable this notification. Background jobs and shell builtins are not detected.");return;}auto*timer=new QTimer(this);jobWatches.insert(t,timer);connect(timer,&QTimer::timeout,this,[this,t,shell,pid]{if(!buttons.contains(t)){stopWatch(t);return;}if(t->getForegroundProcessId()==shell){stopWatch(t);QApplication::alert(this,3000);auto cmd=QStandardPaths::findExecutable("notify-send");if(!cmd.isEmpty())QProcess::startDetached(cmd,{"ARGUS",QString("Foreground job %1 returned control to the shell").arg(pid)});}});timer->start(1000);}
    void copyAllOutput(QTermWidget*t){if(!t)return;QBuffer b;b.open(QIODevice::WriteOnly);t->saveHistory(&b);QApplication::clipboard()->setText(QString::fromUtf8(b.data()));}
    void paneAppearance(QTermWidget*t){if(!t)return;QPointer<QTermWidget> guard(t);bool ok=false;int n=QInputDialog::getInt(this,"ARGUS / pane","Opacity for this session (%)",paneOpacity.value(t,opacityPercent),40,100,1,&ok);if(ok&&guard){paneOpacity[t]=n;t->setTerminalOpacity(n/100.);}}
    void paneSchemeDialog(QTermWidget*t){if(!t)return;QPointer<QTermWidget> guard(t);bool ok=false;auto list=QTermWidget::availableColorSchemes();list.prepend(schemeOverride);auto choice=QInputDialog::getItem(this,"ARGUS / pane","ANSI scheme",list,0,true,&ok);if(ok&&guard&&(QFileInfo(choice).isFile()||list.contains(choice))){paneSchemes[t]=choice;configureTerm(t,false);}}
    void paneFontDialog(QTermWidget*t){if(!t)return;QPointer<QTermWidget> guard(t);bool ok=false;auto f=QFontDialog::getFont(&ok,t->getTerminalFont(),this,"ARGUS / pane font",QFontDialog::MonospacedFonts);if(ok&&guard){paneFont[t]=f;t->setTerminalFont(f);}}
    void resetPaneAppearance(QTermWidget*t){if(!t)return;paneOpacity.remove(t);paneFont.remove(t);paneMotion.remove(t);paneSchemes.remove(t);if(auto*w=workspaceFor(t))w->setPaneMotion(t,motionEnabled);configureTerm(t,false);}
    void detachPane(QTermWidget*t){if(!t||!buttons.contains(t))return;if(recordings.contains(t)||privacy.contains(t)||jobWatches.contains(t)){QMessageBox::information(this,"ARGUS","Stop recording, privacy mode and job notification before detaching.");return;}if(sessions.size()==1){QMessageBox::information(this,"ARGUS","This session is already in its own window.");return;}auto cwd=directoryFor(t);auto *destination=new ArgusWindow(cwd,motionEnabled,opacityPercent,blurEnabled,schemeOverride,shellProgram,{},false,false,true);destination->setAttribute(Qt::WA_DeleteOnClose);destination->options=options;destination->fontPreference=fontPreference;destination->historyPreference=historyPreference;destination->scrollbarPreference=scrollbarPreference;destination->cursorBlinkPreference=cursorBlinkPreference;destination->configureSurface();
        if(readOnly.remove(t))destination->readOnly.insert(t);if(paneOpacity.contains(t))destination->paneOpacity.insert(t,paneOpacity.take(t));if(paneFont.contains(t))destination->paneFont.insert(t,paneFont.take(t));if(paneSchemes.contains(t))destination->paneSchemes.insert(t,paneSchemes.take(t));paneMotion.remove(t);
        auto*w=workspaceFor(t);if(w)w->release(w->indexOf(t));else {stack->removeWidget(t);t->hide();t->setParent(nullptr);}auto*b=buttons.take(t);group->removeButton(b);tabs->removeWidget(b);b->deleteLater();sessions.removeAll(t);QObject::disconnect(t,nullptr,this,nullptr);if(w&&w->count()<=1){if(w->count()==1)stack->addWidget(w->release(w->indexOf(w->first())));workspaces.removeAll(w);stack->removeWidget(w);w->deleteLater();}if(workspaces.isEmpty())setMinimumSize(540,280);syncSplitTabs();activate(sessions.first());destination->attachSession(t);destination->show();destination->activate(t);
    }
    void mergePane(QTermWidget*source,QTermWidget*target,Qt::Orientation orientation){if(!source||!target||source==target||!buttons.contains(source)||!buttons.contains(target)||workspaceFor(target))return;auto*w=workspaceFor(source);if(w&&w->count()>=4)return;if(w&&w->isFocused())w->restoreFocus();if(!w){w=new QuadWorkspace(stack);w->setMotion(motionEnabled);configureWorkspace(w);workspaces.append(w);stack->addWidget(w);stack->removeWidget(source);w->mountFirst(source);setMinimumSize(720,400);}stack->removeWidget(target);if(!w->split(source,target,orientation)){stack->addWidget(target);return;}syncSplitTabs();activate(target);}
    void removeTab(QTermWidget *t,bool ended) {
        if(!buttons.contains(t))return;
        QPointer<QTermWidget> guard(t);if(!ended && QMessageBox::question(this,"ARGUS","Close this terminal session? Running jobs may be interrupted.",QMessageBox::Yes|QMessageBox::Cancel,QMessageBox::Cancel)!=QMessageBox::Yes)return;if(!guard||!buttons.contains(t))return;
        auto *w=workspaceFor(t);QTermWidget *next=current()==t?nullptr:current();
        if(w){w->release(w->indexOf(t));if(!next)next=qobject_cast<QTermWidget*>(w->first());}
        if(auto*f=recordings.take(t)){f->close();f->deleteLater();}privacy.remove(t);readOnly.remove(t);stopWatch(t);paneOpacity.remove(t);paneFont.remove(t);paneMotion.remove(t);paneSchemes.remove(t);
        auto *b=buttons.take(t);group->removeButton(b);tabs->removeWidget(b);b->deleteLater();sessions.removeAll(t);stack->removeWidget(t);t->deleteLater();
        if(w&&w->count()<=1){if(w->count()==1)stack->addWidget(w->release(w->indexOf(w->first())));workspaces.removeAll(w);stack->removeWidget(w);w->deleteLater();}
        if(workspaces.isEmpty())setMinimumSize(540,280);
        if(sessions.isEmpty()){selected=nullptr;closing=true;close();}else{syncSplitTabs();activate(next&&buttons.contains(next)?next:sessions.first());}
    }
    Qt::Edges edgesAt(QPoint p) const {
        Qt::Edges e; if(isMaximized())return e; constexpr int m=9;
        if(p.x()<m)e|=Qt::LeftEdge; if(p.x()>=width()-m)e|=Qt::RightEdge;
        if(p.y()<m)e|=Qt::TopEdge; if(p.y()>=height()-m)e|=Qt::BottomEdge; return e;
    }
    int sheetAlpha() const {return qRound(opacityPercent*255.0/100.0);}
    void applyOpacity(int value) {
        opacityPercent=qBound(40,value,100);
        preferences().setValue("opacity",opacityPercent);
        for(auto *term:buttons.keys()) {
            term->setTerminalOpacity(paneOpacity.value(term,opacityPercent)/100.);
            term->update();
            for(auto *child:term->findChildren<QWidget*>())child->update();
        }
        update(); if(surface)surface->update();scheduleBlur();
        qInfo("ARGUS: glass opacity %d%%",opacityPercent);
    }
    void scheduleBlur() {
        if(blurPending)return; blurPending=true;
        QTimer::singleShot(0,this,[this]{blurPending=false;
#ifdef ARGUS_KWIN_BLUR
            if(windowHandle() && windowHandle()->isExposed() && isVisible()) {
                const bool available=KWindowEffects::isEffectAvailable(KWindowEffects::BlurBehind);
                // KF 6.30 registers the desired region even before the new Wayland
                // background-effect manager reports its capabilities. Do not cancel it
                // based on an asynchronous availability check.
                const bool wanted=blurEnabled&&opacityPercent<100;
                const auto path=cutPath(sheetRect(rect()),options.corner);
                const QRegion region(path.toFillPolygon().toPolygon());
                const bool enabled=wanted&&!region.isEmpty();
                KWindowEffects::enableBlurBehind(windowHandle(),enabled,enabled?region:QRegion());
                const int status=!enabled?0:available?1:2;
                if(status!=lastBlurStatus){
                    qInfo("ARGUS: compositor blur %s (%s)",status==1?"requested; capability advertised":status==0?"disabled":"request registered; capability not advertised (alpha fallback)",qPrintable(QGuiApplication::platformName()));
                    lastBlurStatus=status;
                    update(); // allow pending Wayland surface state to be committed
                }
            }
#else
            if(lastBlurStatus<0){qInfo("ARGUS: built without KF6 blur support (alpha only)");lastBlurStatus=2;}
#endif
        });
    }
};

int main(int argc,char **argv) {
    QStringList command;
    for(int i=1;i<argc;++i) {
        const auto arg=QString::fromLocal8Bit(argv[i]);
        if(arg=="-e"||arg=="--execute") {
            for(int j=i+1;j<argc;++j)command.append(QString::fromLocal8Bit(argv[j]));
            if(command.isEmpty()){qCritical("-e requires a command");return 2;}
            argc=i;argv[i]=nullptr;break;
        }
    }
    QApplication app(argc,argv); app.setStyle("Fusion"); app.setApplicationName("argus-glass"); app.setApplicationDisplayName("ARGUS Terminal"); app.setDesktopFileName("obsidian-argus"); app.setApplicationVersion("0.6.5"); app.setWindowIcon(QIcon::fromTheme("obsidian-argus",QIcon::fromTheme("utilities-terminal")));
    QCommandLineParser parser; parser.setApplicationDescription("ARGUS / native glass terminal"); parser.addHelpOption(); parser.addVersionOption();
    QCommandLineOption dir(QStringList{"workdir","working-directory"},"Initial working directory","directory",QDir::currentPath());
    QCommandLineOption noMotion("no-motion","Disable animated reflections"); QCommandLineOption opaque("opaque","Disable window translucency");
    QCommandLineOption translucent("translucent","Enable translucency (now the default)");
    QCommandLineOption opacity("opacity","Glass opacity, from 40 to 100 percent","percent","55");
    QCommandLineOption quadMode("quad","Start with four terminal panes (optional preset)");
    QCommandLineOption emberLayout("ember-layout","Start with SHELL, ANALYSIS and OPS tabs (three independent shells, no split)");
    QCommandLineOption singleMode("single","Start with one terminal session (default)");
    QCommandLineOption noBlur("no-blur","Disable compositor blur, keep actual alpha");
    QCommandLineOption scheme("scheme","QTermWidget color scheme name or full path","scheme"); QCommandLineOption shell("shell","Shell executable","path");
    QCommandLineOption hold(QStringList{"hold","noclose"},"Keep terminal open after the executed command exits");
    QCommandLineOption title(QStringList{"T","title"},"Window title","title");
    parser.addOptions({dir,noMotion,opaque,translucent,opacity,noBlur,quadMode,singleMode,emberLayout,scheme,shell,hold,title});
    parser.addPositionalArgument("directory","Optional local working directory","[directory]");
    parser.process(app);
    const auto positional=parser.positionalArguments();
    if(positional.size()>1||(!positional.isEmpty()&&parser.isSet(dir))){qCritical("Expected one working directory");return 2;}
    const auto requestedDir=positional.isEmpty()?parser.value(dir):positional.first();
    QString wd=QDir(requestedDir).absolutePath();
    if(!QFileInfo(wd).isDir()) {qCritical("Invalid working directory");return 2;}
    if(!command.isEmpty()){
        QString program=command.first();
        if(!program.contains('/'))program=QStandardPaths::findExecutable(program);
        else program=QFileInfo(QDir(wd).absoluteFilePath(program)).absoluteFilePath();
        if(program.isEmpty()||!QFileInfo(program).isExecutable()){qCritical("Command not executable");return 2;}
        command[0]=program;
    }
    auto prefs=preferences();
    bool validOpacity=false; int pct=(parser.isSet(opacity)?parser.value(opacity):prefs.value("opacity",55).toString()).toInt(&validOpacity);
    if(!validOpacity||pct<40||pct>100){qCritical("--opacity expects an integer from 40 to 100");return 2;}
    if(parser.isSet(opaque))pct=100;
    QString sh=parser.value(shell); if(sh.isEmpty())sh=prefs.value("shell").toString();if(sh.isEmpty())sh=qEnvironmentVariable("SHELL");
    if(sh.isEmpty()||!QFileInfo(sh).isExecutable())sh=QStandardPaths::findExecutable("zsh");
    if(sh.isEmpty())sh=QStringLiteral("/bin/bash");
    if(!QFileInfo(sh).isExecutable()){qCritical("No executable shell found");return 2;}
    // Konsole color-scheme files are optional; never edit them.
    QTermWidget::addCustomColorSchemeDir(QDir::homePath()+"/.local/share/konsole");
    QString chosen=parser.value(scheme);if(chosen.isEmpty())chosen=prefs.value("scheme").toString();
    if(chosen.isEmpty()||(!QFileInfo(chosen).isFile()&&!QTermWidget::availableColorSchemes().contains(chosen))) {
        chosen=QDir(QCoreApplication::applicationDirPath()).absoluteFilePath("../share/argus-glass/ArgusDark.colorscheme");
        if(!QFileInfo::exists(chosen)) chosen=QStringLiteral(ARGUS_SOURCE_SCHEME);
        if(!QFileInfo::exists(chosen)) { qCritical("ARGUS dark color scheme missing"); return 3; }
    }
    QPalette pal=app.palette(); pal.setColor(QPalette::Window,QColor(SheetRgb,SheetRgb,SheetRgb));
    pal.setColor(QPalette::Base,QColor(SheetRgb,SheetRgb,SheetRgb)); pal.setColor(QPalette::WindowText,QColor(224,224,224));
    pal.setColor(QPalette::Text,QColor(224,224,224)); pal.setColor(QPalette::Button,QColor(26,26,26));
    pal.setColor(QPalette::ButtonText,QColor(224,224,224));pal.setColor(QPalette::Highlight,QColor(125,54,0));pal.setColor(QPalette::HighlightedText,QColor(245,245,245));pal.setColor(QPalette::Link,QColor(255,145,45)); pal.setColor(QPalette::Accent,QColor(255,119,0));app.setPalette(pal);
    app.setStyleSheet("QScrollBar:vertical{width:6px;background:transparent;margin:0;} QScrollBar::handle:vertical{background:#75401c;min-height:20px;border-radius:0;} QScrollBar::handle:vertical:hover{background:#ff9b38;} QScrollBar::add-line:vertical,QScrollBar::sub-line:vertical{height:0;} QScrollBar::add-page:vertical,QScrollBar::sub-page:vertical{background:transparent;} QToolTip{background:#101010;color:#eeeeee;border:1px solid #a44900;padding:5px;} QDialog QPushButton{background:#17110e;border:1px solid #714019;padding:5px 10px;} QDialog QPushButton:hover{border-color:#ff9837;color:#ffca94;} QDialog QLineEdit,QDialog QComboBox,QDialog QSpinBox{background:#101010;border:1px solid #664025;padding:4px;} QDialog QLineEdit:focus,QDialog QComboBox:focus,QDialog QSpinBox:focus{border-color:#ff7900;}");
    if(parser.isSet(quadMode)&&parser.isSet(singleMode)){qCritical("Choose --quad or --single, not both");return 2;}
    if(parser.isSet(emberLayout)&&(parser.isSet(quadMode)||parser.isSet(singleMode)||!command.isEmpty())){qCritical("--ember-layout cannot be combined with --single, --quad or -e");return 2;}
    const bool startQuad=parser.isSet(quadMode)&&command.isEmpty();
    ArgusWindow win(wd,!parser.isSet(noMotion)&&prefs.value("motion",true).toBool(),pct,!parser.isSet(noBlur)&&prefs.value("blur",true).toBool(),chosen,sh,command,parser.isSet(hold),startQuad); if(parser.isSet(emberLayout))win.openConceptTabs(); if(parser.isSet(title))win.setWindowTitle(parser.value(title)); win.show(); return app.exec();
}
