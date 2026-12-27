import sys;sys.path.insert(0,'.')
from load import *
import struct,subprocess
v0,f,g=obj(D+'3dobjs/base.obj'); g=np.array(g); n=len(v0)
T=lambda p:target(p,n)
male=v0+T('macrodetails/caucasian-male-young.target')+T('macrodetails/universal-male-young-averagemuscle-averageweight.target')
fem=v0+T('macrodetails/caucasian-female-young.target')+T('macrodetails/universal-female-young-averagemuscle-averageweight.target')
extra=os.environ.get('EXTRA')
CUT=1.3
keepg={'body':0,'helper-upper-teeth':1,'helper-lower-teeth':1,'helper-tongue':2}
for i in('l','r'):
    for k in '12': keepg[f'helper-{i}-eyelashes-{k}']=3
tris=[];mat=[]
for a,b in zip(f,g):
    if b not in keepg or min(male[i][1] for i in a)<CUT: continue
    q=[a[0],a[1],a[2]],([a[0],a[2],a[3]] if len(a)==4 else None)
    for t in q:
        if t: tris.append(t);mat.append(keepg[b])
used=sorted({i for t in tris for i in t}); ix={o:i for i,o in enumerate(used)}
tris=np.array([[ix[i] for i in t] for t in tris]); used=np.array(used)
vm=np.zeros(len(used),int)
for t,m in zip(tris,mat): vm[t]=m
P=male[used];F=fem[used];U=v0[used]
# ochi: centru si raza
eyes=[]
for s in 'lr':
    i=sorted({i for a,b in zip(f,g) if b==f'helper-{s}-eye' for i in a})
    for M in (male,fem):
        p=M[i]; c=(p.max(0)+p.min(0))/2; r=(p.max(0)-p.min(0)).max()/2; eyes.append([*c,r])
names=sorted(x[:-7] for x in os.listdir(D+'targets/expression/units/caucasian') if x.endswith('.target'))
shapes=[]
for x in names:
    d=T(f'expression/units/caucasian/{x}.target')[used]; i=np.where(abs(d).max(1)>4e-4)[0]; shapes.append((x,i,d[i]))
r=json.load(open(D+'rigs/default.mhskel')); W=json.load(open(D+'rigs/default_weights.mhw'))['weights']
B=r['bones'];J=r['joints']
want=['spine04','spine03','spine02','spine01','neck01','neck02','neck03','head']
for s in 'LR':
    want+=[f'{b}.{s}' for b in('clavicle','shoulder01','upperarm01','upperarm02','lowerarm01','lowerarm02','wrist')]
    want+=[f'finger{a}-{b}.{s}' for a in range(1,6) for b in range(1,4)]
print([x for x in want if x not in B])
def near(b):
    while b and b not in want: b=B[b]['parent']
    return want.index(b) if b else 0
bones=[]
for b in want:
    j=J[B[b]['head']]; t=J[B[b]['tail']]; p=B[b]['parent']
    bones.append((-1 if b=='spine04' else near(p),male[j].mean(0),fem[j].mean(0),male[t].mean(0)))
Wt=np.zeros((n,len(want)))
for b,l in W.items():
    k=near(b) if b in B else 0
    for i,w in l: Wt[i,k]+=w
Wt=Wt[used]; Wt[Wt.sum(1)==0,0]=1
top=np.argsort(-Wt,1)[:,:4]; tw=np.take_along_axis(Wt,top,1); tw/=tw.sum(1,keepdims=True)
q=np.floor(tw*255).astype(int); q[:,0]+=255-q.sum(1)
print(len(used),len(tris),len(names),'max',abs(P).max(), eyes)
S=1/2048.
with open('avatar.raw','wb') as o:
    o.write(b'ARGAV001'+struct.pack('<5I',len(used),len(tris),len(shapes),len(want),0))
    o.write(np.round(P/S).astype('<i2').tobytes()+np.round(F/S).astype('<i2').tobytes()+np.round(U/S).astype('<i2').tobytes())
    o.write(top.astype('u1').tobytes()+q.astype('u1').tobytes()+vm.astype('u1').tobytes())
    o.write(tris.astype('<u2').tobytes())
    for x,i,d in shapes: o.write(struct.pack('<I',len(i))+i.astype('<u2').tobytes()+np.round(d/S*8).astype('<i2').tobytes())
    for p,h,h2,t in bones: o.write(struct.pack('<i6f',p,*h,*h2))
    o.write(np.array(eyes,'<f4').tobytes())
json.dump({'shapes':names,'bones':want},open('names.json','w'))
print(list(enumerate(names)));print(list(enumerate(want)));print(os.path.getsize('avatar.raw'))
for b,(p,h,h2,t) in zip(want[:20],bones): print(b,p,h.round(2),t.round(2))
