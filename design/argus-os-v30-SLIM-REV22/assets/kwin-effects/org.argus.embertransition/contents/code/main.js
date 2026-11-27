/* SPDX-License-Identifier: GPL-2.0-or-later */
// ARGUS: use compositor transforms only; no custom shader or window content changes.
"use strict";
const emberOpenRole = Effect.WindowAddedGrabRole;
const emberCloseRole = Effect.WindowClosedGrabRole;
function eligible(w) {
    return w.managed && w.visible && !w.lockScreen && !w.outline && !w.popupWindow && !w.fullScreen &&
        !w.desktopWindow && !w.dock && !w.specialWindow && (w.normalWindow || w.dialog) &&
        !/kscreenlocker|ksmserver|ksplashqml|sddm|spectacle/i.test(String(w.windowClass));
}
function release(w, key, role) {
    if (w[key]) { const ids=w[key]; delete w[key]; cancel(ids); }
    effect.ungrab(w, role);
}
function start(w, closing) {
    if (effects.hasActiveFullScreenEffect || !eligible(w) || (closing && w.skipsCloseAnimation)) return;
    const role=closing?emberCloseRole:emberOpenRole;
    const key=closing?"argusCloseIds":"argusOpenIds";
    if (!effect.grab(w, role)) return;
    if (closing && w.argusOpenIds) release(w,"argusOpenIds",emberOpenRole);
    const compact={value1:0.95,value2:0.78};
    const full={value1:1.0,value2:1.0};
    try {
        w[key]=animate({window:w, duration:animationTime(closing?180:240),
            curve:closing?QEasingCurve.InCubic:QEasingCurve.OutCubic,
            keepAlive:closing, animations:[
                {type:Effect.Scale,from:closing?full:compact,to:closing?compact:full},
                {type:Effect.Opacity,from:closing?1:0,to:closing?0:1}
            ]});
    } catch (e) { effect.ungrab(w,role); console.warn("ARGUS transition:",String(e)); }
}
effects.windowAdded.connect(w=>start(w,false));
effects.windowClosed.connect(w=>start(w,true));
effects.windowDataChanged.connect((w,role)=>{
    if(role===emberOpenRole && w.argusOpenIds && effect.isGrabbed(w,role)) release(w,"argusOpenIds",role);
    if(role===emberCloseRole && w.argusCloseIds && effect.isGrabbed(w,role)) release(w,"argusCloseIds",role);
});
// KWin 6.7 emits animationEnded per attribute with an unspecified ID. Both tracks have equal durations.
effect.animationEnded.connect(w=>{
    if(w.argusOpenIds){delete w.argusOpenIds;effect.ungrab(w,emberOpenRole);}
    if(w.argusCloseIds){delete w.argusCloseIds;effect.ungrab(w,emberCloseRole);}
});
