// SPDX-License-Identifier: GPL-2.0-or-later
// Thin KDE/Qt bindings: getters, ownership, signals, and virtual dispatch.
// No gait, velocity, head selection, lease, theme generation, or rest policy.
#include "kwin.h"
#include <plugin.h>
#include <input.h>
#include <input_event.h>
#include <pointer_input.h>
#include <cursor.h>
#include <cursorsource.h>
#include <workspace.h>
#include <window.h>
#include <wayland_server.h>
#include <wayland/surface.h>
#include <core/graphicsbufferview.h>
#include <core/output.h>
#include <QAction>
#include <QDBusConnection>
#include <QPointer>
#include <QTimer>
#include <QTransform>
#include <KGlobalAccel>
#include <map>

class RustPlatform : public KWin::Plugin,public KWin::InputEventFilter {
    Q_OBJECT
    Q_CLASSINFO("D-Bus Interface","local.MouseFriends.Platform")
public:
    RustPlatform():KWin::InputEventFilter(KWin::InputFilterOrder::ScreenEdge) {
        state=bee_platform_new(this);
        auto cursors=KWin::Cursors::self();
        connect(cursors->mouse(),&KWin::Cursor::cursorChanged,this,[this]{event(1);});
        connect(cursors,&KWin::Cursors::hiddenChanged,this,[this]{event(1);});
        connect(cursors->mouse(),&KWin::Cursor::posChanged,this,[this]{event(2);});
        connect(KWin::waylandServer(),&KWin::WaylandServer::lockStateChanged,this,[this]{event(1);});
        connect(KWin::input(),&KWin::InputRedirection::deviceAdded,this,[this](KWin::InputDevice *device){devices[quintptr(device)]=device;event(3,quintptr(device));});
        connect(KWin::input(),&KWin::InputRedirection::deviceRemoved,this,[this](KWin::InputDevice *device){event(4,quintptr(device));devices.erase(quintptr(device));});
        KWin::input()->installInputEventFilter(this);
        bee_platform_start(state);
    }
    ~RustPlatform()override{
        KWin::input()->uninstallInputEventFilter(this);
        auto old=state;state=nullptr;bee_platform_free(old);
        while(!intercepts.empty())bee_bind_intercept(this,intercepts.begin()->first,false);
        for(auto [key,action]:actions)KGlobalAccel::self()->removeAllShortcuts(action);
    }
    void event(int kind,uint64_t id=0,double x=0,double y=0){if(state)bee_platform_event(state,kind,id,x,y);}
    bool pointerButton(KWin::PointerButtonEvent *event)override{this->event(5,uint64_t(event->nativeButton),double(event->state));return false;}
    bool pointerAxis(KWin::PointerAxisEvent *)override{event(6);return false;}
    bool pointerMotion(KWin::PointerMotionEvent *motion)override{event(8,uint64_t(motion->warp));return false;}
    bool keyboardKey(KWin::KeyboardKeyEvent *event)override{return state && bee_platform_key(state,int(event->key),event->state==KWin::KeyboardKeyState::Pressed);}
    uint64_t remember(KWin::CursorSource *source){auto id=quintptr(source);sources[id]=source;return id;}
    KWin::CursorSource *source(uint64_t id){return id?sources[id].data():KWin::Cursors::self()->mouse()->source();}
public Q_SLOTS:
    QString request(const QString &payload){
        if(!state)return {};auto text=payload.toUtf8();char *result=bee_platform_request(state,text.constData());
        QString answer=QString::fromUtf8(result);bee_platform_string_free(result);return answer;
    }
Q_SIGNALS:
    void changed(const QString &payload);
    void cursor(const QByteArray &pixels,const QString &metadata);
public:
    void *state=nullptr;
    std::map<int,QTimer *> timers;
    std::map<uint64_t,QPointer<KWin::CursorSource>> sources;
    std::map<uint64_t,QPointer<KWin::Window>> windows;
    std::map<uint64_t,QPointer<KWin::InputDevice>> devices;
    std::map<uint64_t,QMetaObject::Connection> intercepts;
    std::map<QString,QAction *> actions;
    QMetaObject::Connection sourceChanged,sourceDestroyed;
};
static BeeRect rect(const auto &r){return{double(r.x()),double(r.y()),double(r.width()),double(r.height())};}
static void raster(KWin::CursorSource *source,QImage image,const QByteArray &name,int kind,void *user,RasterCallback callback){
    QPointF hotspot=source?source->hotspot():QPointF();
    if(source && !source->size().isEmpty() && !image.isNull() && image.size()!=source->size().toSize())
        image=image.scaled(source->size().toSize(),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
    image=image.convertToFormat(QImage::Format_ARGB32_Premultiplied);
    BeeRaster result{reinterpret_cast<const uint32_t *>(image.constBits()),size_t(image.sizeInBytes()/4),uint32_t(image.width()),uint32_t(image.height()),hotspot.x(),hotspot.y(),name.constData(),uint64_t(quintptr(source)),kind,!source||source->isBlank()};
    callback(user,&result);
}
extern "C" {
bool bee_bind_bus(void *ctx,bool enable,const char *service,const char *object){
    auto c=static_cast<RustPlatform *>(ctx);auto bus=QDBusConnection::sessionBus();
    if(enable)return bus.registerService(service)&&bus.registerObject(object,c,QDBusConnection::ExportAllSlots|QDBusConnection::ExportAllSignals);
    bus.unregisterObject(object);bus.unregisterService(service);return true;
}
void bee_bind_emit(void *ctx,const char *text){Q_EMIT static_cast<RustPlatform *>(ctx)->changed(QString::fromUtf8(text));}
void bee_bind_emit_cursor(void *ctx,const uint8_t *bytes,size_t length,const char *metadata){Q_EMIT static_cast<RustPlatform *>(ctx)->cursor(QByteArray(reinterpret_cast<const char *>(bytes),qsizetype(length)),QString::fromUtf8(metadata));}
void bee_bind_timer(void *ctx,int tag,int milliseconds,bool single,bool active){
    auto c=static_cast<RustPlatform *>(ctx);auto &timer=c->timers[tag];
    if(!timer){timer=new QTimer(c);timer->setTimerType(Qt::PreciseTimer);QObject::connect(timer,&QTimer::timeout,c,[c,tag]{c->event(tag);});}
    timer->setSingleShot(single);timer->setInterval(milliseconds);if(active)timer->start();else timer->stop();
}
uint64_t bee_bind_current_source(){return quintptr(KWin::Cursors::self()->mouse()->source());}
BeePoint bee_bind_position(){auto p=KWin::input()->globalPointer();return{p.x(),p.y()};}
bool bee_bind_locked(){return KWin::waylandServer()->isScreenLocked();}
bool bee_bind_constrained(){return KWin::input()->pointer()->isConstrained();}
uint32_t bee_bind_buttons(){return uint32_t(KWin::input()->pointer()->buttons());}
bool bee_bind_hidden(){return KWin::Cursors::self()->isCursorHidden();}
void bee_bind_cursor_read(void *ctx,uint64_t id,void *user,RasterCallback callback){
    auto c=static_cast<RustPlatform *>(ctx);auto source=c->source(id);c->remember(source);
    if(auto shape=qobject_cast<KWin::ShapeCursorSource *>(source))raster(source,shape->image(),shape->shape(),1,user,callback);
    else if(auto surface=qobject_cast<KWin::SurfaceCursorSource *>(source)){
        QImage image;if(auto s=surface->surface();s&&s->buffer()){KWin::GraphicsBufferView view(s->buffer());if(!view.isNull())image=view.image()->copy();}
        raster(source,image,"client-surface",2,user,callback);
    }else raster(source,{},"",0,user,callback);
}
void bee_bind_theme_read(void *,const char *name,size_t index,void *user,RasterCallback callback){
    const auto sprites=KWin::input()->pointer()->cursorTheme().shape(QByteArray(name));
    if(index>=size_t(sprites.size()))return;const auto &sprite=sprites[index];
    QImage image=sprite.data().convertToFormat(QImage::Format_ARGB32_Premultiplied);auto hot=sprite.hotspot();
    BeeRaster value{reinterpret_cast<const uint32_t *>(image.constBits()),size_t(image.sizeInBytes()/4),uint32_t(image.width()),uint32_t(image.height()),hot.x(),hot.y(),name,0,1,false};callback(user,&value);
}
void bee_bind_source_watch(void *ctx,uint64_t id){
    auto c=static_cast<RustPlatform *>(ctx);QObject::disconnect(c->sourceChanged);QObject::disconnect(c->sourceDestroyed);
    if(auto source=c->source(id)){
        c->sourceChanged=QObject::connect(source,&KWin::CursorSource::changed,c,[c]{c->event(1);});
        c->sourceDestroyed=QObject::connect(source,&QObject::destroyed,c,[c]{QTimer::singleShot(0,c,[c]{c->event(1);});});
    }
}
bool bee_bind_source_set(void *ctx,uint64_t id){
    auto c=static_cast<RustPlatform *>(ctx);auto source=id?c->source(id):nullptr;
    KWin::Cursors::self()->mouse()->setSource(source);return source||!id;
}
uint64_t bee_bind_shape_new(void *ctx,const char *directory,const char *themeName,const char *shapeName){
    auto c=static_cast<RustPlatform *>(ctx);KWin::CursorTheme theme(QString::fromUtf8(themeName),32,1,{QString::fromUtf8(directory)});
    if(theme.isEmpty())return 0;auto source=new KWin::ShapeCursorSource(c);source->setTheme(theme);source->setShape(shapeName);return c->remember(source);
}
void bee_bind_shape_notify(void *ctx,uint64_t id){if(auto source=static_cast<RustPlatform *>(ctx)->source(id))Q_EMIT source->changed();}
void bee_bind_windows(void *ctx,void *user,WindowCallback callback){
    auto c=static_cast<RustPlatform *>(ctx);
    for(auto window:KWin::workspace()->stackingOrder()){
        const auto id=window->internalId().toString().toUtf8(),title=window->captionNormal().toUtf8(),caption=window->caption().toUtf8(),cls=window->resourceClass().toUtf8(),name=window->resourceName().toUtf8(),file=window->desktopFileName().toUtf8();
        auto handle=quintptr(window);c->windows[handle]=window;
        BeeWindow record{handle,id.constData(),title.constData(),caption.constData(),cls.constData(),name.constData(),file.constData(),window->pid(),rect(window->frameGeometry()),rect(window->clientGeometry()),window==KWin::workspace()->activeWindow(),window->isMinimized(),window->isHidden(),window->isDeleted(),window->isFullScreen()};callback(user,&record);
    }
}
bool bee_bind_window_activate(void *ctx,uint64_t id){auto w=static_cast<RustPlatform *>(ctx)->windows[id];if(!w)return false;KWin::workspace()->activateWindow(w,true);return true;}
void bee_bind_devices(void *ctx,void *user,DeviceCallback callback){
    auto c=static_cast<RustPlatform *>(ctx);for(auto device:KWin::input()->devices()){auto id=quintptr(device);c->devices[id]=device;callback(user,id,device->metaObject()->className(),device->isPointer());}
}
bool bee_bind_intercept(void *ctx,uint64_t id,bool enabled){
    auto c=static_cast<RustPlatform *>(ctx);auto device=c->devices[id];auto pointer=KWin::input()->pointer();
    if(!enabled){
        if(auto it=c->intercepts.find(id);it!=c->intercepts.end()){
            QObject::disconnect(it->second);c->intercepts.erase(it);
            if(device)QObject::connect(device,&KWin::InputDevice::pointerMotion,pointer,&KWin::PointerInputRedirection::processMotion,Qt::UniqueConnection);
        }return true;
    }
    if(!device)return false;if(c->intercepts.count(id))return true;
    if(!QObject::disconnect(device,&KWin::InputDevice::pointerMotion,pointer,&KWin::PointerInputRedirection::processMotion))return false;
    c->intercepts[id]=QObject::connect(device,&KWin::InputDevice::pointerMotion,c,[c](const QPointF &delta,const QPointF &raw,std::chrono::microseconds stamp,KWin::InputDevice *device){
        if(!c->state||!bee_platform_motion(c->state,quintptr(device),delta.x(),delta.y(),raw.x(),raw.y(),uint64_t(stamp.count())))KWin::input()->pointer()->processMotion(delta,raw,stamp,device);
    });return true;
}
void bee_bind_motion(void *ctx,uint64_t id,double x,double y,double rx,double ry,uint64_t stamp){
    auto device=static_cast<RustPlatform *>(ctx)->devices[id];if(!device)return;
    auto pointer=KWin::input()->pointer();pointer->processMotion({x,y},{rx,ry},std::chrono::microseconds(stamp),device);pointer->processFrame(device);
}
BeeRect bee_bind_output_at(double x,double y){if(auto output=KWin::workspace()->outputAt({x,y}))return rect(output->geometry());return{};}
void bee_bind_warp(double x,double y){KWin::input()->pointer()->warp({x,y});}
void bee_bind_hide(bool hidden){if(hidden)KWin::Cursors::self()->hideCursor();else KWin::Cursors::self()->showCursor();}
bool bee_bind_shortcut(void *ctx,const char *name,const char *sequence){
    auto c=static_cast<RustPlatform *>(ctx);const auto key=QString::fromUtf8(name);auto &action=c->actions[key];
    if(!action){action=new QAction(c);action->setObjectName(key);action->setText(key);QObject::connect(action,&QAction::triggered,c,[c]{c->event(7);});}
    if(!*sequence){KGlobalAccel::self()->removeAllShortcuts(action);return true;}
    return KGlobalAccel::self()->setShortcut(action,{QKeySequence(QString::fromUtf8(sequence))},KGlobalAccel::NoAutoloading);
}
void bee_bind_rotate(const uint32_t *pixels,uint32_t width,uint32_t height,double degrees,double hx,double hy,void *user,RasterCallback callback){
    QImage image(reinterpret_cast<const uchar *>(pixels),int(width),int(height),int(width*4),QImage::Format_ARGB32_Premultiplied);
    QTransform rotation;rotation.rotate(degrees);QImage frame=image.transformed(rotation,Qt::SmoothTransformation);
    const QPointF point=QImage::trueMatrix(rotation,int(width),int(height)).map(QPointF(hx,hy));
    BeeRaster result{reinterpret_cast<const uint32_t *>(frame.constBits()),size_t(frame.sizeInBytes()/4),uint32_t(frame.width()),uint32_t(frame.height()),point.x(),point.y(),"",0,0,false};callback(user,&result);
}
void bee_bind_scale(const uint32_t *pixels,uint32_t width,uint32_t height,uint32_t outWidth,uint32_t outHeight,void *user,RasterCallback callback){
    QImage image(reinterpret_cast<const uchar *>(pixels),int(width),int(height),int(width*4),QImage::Format_ARGB32_Premultiplied);
    QImage frame=image.scaled(int(outWidth),int(outHeight),Qt::IgnoreAspectRatio,Qt::SmoothTransformation);
    BeeRaster result{reinterpret_cast<const uint32_t *>(frame.constBits()),size_t(frame.sizeInBytes()/4),uint32_t(frame.width()),uint32_t(frame.height()),0,0,"",0,0,false};callback(user,&result);
}
}
class RustPlatformFactory:public KWin::PluginFactory{
    Q_OBJECT
    Q_PLUGIN_METADATA(IID PluginFactory_iid FILE "metadata.json")
    Q_INTERFACES(KWin::PluginFactory)
public:std::unique_ptr<KWin::Plugin> create()const override{return std::make_unique<RustPlatform>();}
};
#include "kwin.moc"
