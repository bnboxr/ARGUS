import numpy as np, json, glob, os
D=os.environ['MAKEHUMAN']+'/makehuman/data/'
def obj(p):
    v=[];f=[];g=[];cur=''
    for l in open(p):
        s=l.split()
        if not s: continue
        if s[0]=='v': v.append([float(x) for x in s[1:4]])
        elif s[0]=='g': cur=s[1]
        elif s[0]=='f': f.append([int(x.split('/')[0])-1 for x in s[1:]]);g.append(cur)
    return np.array(v),f,g
def target(p,n):
    d=np.zeros((n,3))
    for l in open(D+'targets/'+p):
        s=l.split()
        if len(s)==4 and s[0][0]!='#': d[int(s[0])]=[float(x) for x in s[1:]]
    return d
