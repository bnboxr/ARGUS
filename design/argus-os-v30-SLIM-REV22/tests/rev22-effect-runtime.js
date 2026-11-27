// Mock the documented KWin JS interface. This tests event routing, not compositor rendering.
const vm=require('node:vm'),fs=require('node:fs'),assert=require('node:assert/strict');
const path=require('node:path');
const signal=()=>({connect(f){this.cb=f},emit(...a){this.cb(...a)}});
const events={windowAdded:signal(),windowClosed:signal(),windowDataChanged:signal(),hasActiveFullScreenEffect:false};
const calls=[],grabs=new Map();
const api={windowAdded:1,windowClosed:2,Scale:3,Opacity:4,WindowAddedGrabRole:1,WindowClosedGrabRole:2};
const e={animationEnded:signal(),grab(w,r){if(grabs.get(r)==='other')return false;grabs.set(r,w);return true},ungrab(w,r){if(grabs.get(r)===w)grabs.delete(r)},isGrabbed(w,r){return grabs.get(r)==='other'}};
vm.runInNewContext(fs.readFileSync(path.join(__dirname,'../assets/kwin-effects/org.argus.embertransition/contents/code/main.js'),'utf8'),{effect:e,effects:events,Effect:api,QEasingCurve:{InCubic:1,OutCubic:2},animationTime:x=>x,animate:x=>{calls.push(x);return [calls.length]},cancel:x=>calls.push({cancel:x}),console});
let w={managed:true,visible:true,normalWindow:true,windowClass:'dolphin org.kde.dolphin'};
for(const x of [{lockScreen:true},{popupWindow:true},{fullScreen:true},{windowClass:'kscreenlocker_greet'},{dock:true},{visible:false}]) events.windowAdded.emit({...w,...x});
assert.equal(calls.length,0);events.windowAdded.emit(w);assert.equal(calls[0].duration,240);assert.equal(calls[0].animations[0].from.value2,.78);assert.ok(w.argusOpenIds);
events.windowClosed.emit(w);assert.ok(calls[1].cancel);assert.equal(calls[2].duration,180);assert.ok(w.argusCloseIds);e.animationEnded.emit(w);assert.equal(w.argusCloseIds,undefined);assert.equal(grabs.size,0);
grabs.set(1,'other');events.windowAdded.emit(w);assert.equal(calls.length,3);console.log('KWin mocked event test OK');
