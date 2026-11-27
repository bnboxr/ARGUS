#!/usr/bin/env python3
"""Procedural monochrome terrain: no screenshot or photo is used as a wallpaper.
Algorithm: seeded fBm -> ridge height fields -> normals and atmospheric fog -> light.
Inspired by the method (not copied implementation) of hsmc_animated-6.html.
"""
import argparse
from pathlib import Path
import numpy as np
from PIL import Image
from scipy.ndimage import zoom, gaussian_filter

SEED = 240611

def noise(h, w, seed=0, octaves=6):
    rng = np.random.default_rng(SEED + seed)
    out=np.zeros((h,w),dtype=np.float32)
    total=0.0
    for i in range(octaves):
        rh=max(3,2**(i+2));rw=max(3,int(rh*w/h))
        v=rng.random((rh,rw),dtype=np.float32)
        enlarged=zoom(v,(h/rh,w/rw),order=3,mode='reflect')[:h,:w]
        if enlarged.shape != (h,w):
            enlarged=np.asarray(Image.fromarray((np.clip(enlarged,0,1)*255).astype('uint8')).resize((w,h),Image.Resampling.BICUBIC),dtype=np.float32)/255
        weight=0.52**i
        out+=enlarged*weight;total+=weight
    return (out/total-.5)*2

def silhouette(w,seed,base,amplitude,peakx=None):
    rng=np.random.default_rng(SEED+seed)
    x=np.linspace(0,1,w,dtype=np.float32)
    raw=np.zeros(w,dtype=np.float32)
    for i in range(8):
        spacing=max(5,8*(2**i)); points=rng.normal(0,1,spacing).astype(np.float32)
        base_x=np.linspace(0,1,spacing)
        raw+=np.interp(x,base_x,points)*(.54**i)
    raw=gaussian_filter(raw,2)
    if peakx is not None:
        raw+=(np.maximum(0,1-np.abs((x-peakx)/.2))**1.4)*2.4
    return base-amplitude*raw

def generate(w=1920,h=1080):
    yy,xx=np.mgrid[0:h,0:w].astype(np.float32)
    X=xx/max(w-1,1); Y=yy/max(h-1,1)
    sky_noise=noise(h,w,19,7)
    clouds=noise(h,w,29,7)
    c=np.clip(16+19*sky_noise+16*clouds+13*np.exp(-((Y-.24)/.19)**2),4,85)
    # Mountain layers, from the far mountain wall to foreground rocks.
    layers=[(37,.43,.10,.45,0.53),(53,.55,.075,.23,None),(66,.69,.080,.30,None),(91,.84,.077,.27,None)]
    for seed,base,amp,delta,peak in layers:
        ridge=silhouette(w,seed,base*h,amp*h,peak)
        height = yy-ridge[None,:]
        inside=height>=0
        rock=noise(h,w,seed+101,5)
        striations=np.sin((xx*.065+yy*.10)+noise(h,w,seed+201,4)*10)
        slope=np.gradient(ridge)
        face=np.clip(26-12*rock-8*np.abs(striations)+8*noise(h,w,seed+303,5),4,62)
        layerbrightness=(face*(1-delta))
        fog=np.exp(-np.clip(height,0,None)/(65+seed*.9))*10
        c=np.where(inside,layerbrightness+fog,c)
        # fog line above each ridge: neutral silver but never cyan
        mist=np.exp(-((height+19)/(24+seed*.22))**2)*(6.5 if seed<70 else 3.5)
        c+=np.where(~inside,mist,0)
    water=(X>.53)&(Y>.84)
    waves=np.abs(np.sin(yy*.62+xx*.032+noise(h,w,118,4)*15))
    glint=np.exp(-((X-.88)/.038)**2)*(14+15*waves)*np.exp(-((Y-.9)/.13)**2)
    c=np.where(water,np.maximum(c,12+waves*4+glint),c)
    fogbank=np.exp(-((Y-.8)/.08)**2)*(5+noise(h,w,333,4)*5)
    c=c+fogbank
    vignette=1-.28*((X-.5)/.5)**2-.11*((Y-.42)/.6)**2
    rng=np.random.default_rng(SEED)
    grain=rng.normal(0,.8,(h,w))
    c=np.clip((c*vignette+grain),2,114).astype('uint8')
    return Image.fromarray(np.stack([c,c,c],axis=-1),mode='RGB')

if __name__=='__main__':
    pa=argparse.ArgumentParser();pa.add_argument('output');pa.add_argument('--width',type=int,default=1920);pa.add_argument('--height',type=int,default=1080)
    a=pa.parse_args();Path(a.output).parent.mkdir(parents=True,exist_ok=True);generate(a.width,a.height).save(a.output,optimize=True)
