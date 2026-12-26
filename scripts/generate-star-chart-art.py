"""Original procedural Star Chart artwork for Warframe Nexus.

No game textures, screenshots, logos, or geometry are copied. The palette and
silhouettes are an artistic interpretation of manually observed region views.
Run with Python, Pillow and NumPy to regenerate the two offline size tiers.
"""
from pathlib import Path
import math
import sys
import numpy as np
from PIL import Image, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parents[1]
OUT = ROOT / "assets" / "star-chart"
OUT.mkdir(parents=True, exist_ok=True)
N, EXT = 640, 1.48
R = N / (2 * EXT)
Y, X = np.mgrid[0:N, 0:N].astype(np.float32)
X, Y = (X + .5 - N/2)/R, (Y + .5 - N/2)/R
Z = np.sqrt(np.maximum(0, 1 - X*X - Y*Y))
TAU = math.tau
def smooth(v): return v*v*(3-2*v)
def noise(x, y, z, seed):
    ix, iy, iz = np.floor(x).astype(np.int32), np.floor(y).astype(np.int32), np.floor(z).astype(np.int32)
    u, v, w = smooth(x-ix), smooth(y-iy), smooth(z-iz)
    def h(a,b,c):
        q = (a.astype(np.uint32)*np.uint32(73856093) ^
             b.astype(np.uint32)*np.uint32(19349663) ^
             c.astype(np.uint32)*np.uint32(83492791) ^ np.uint32(seed*1274126177 % 2**32))
        q ^= q >> 13
        q *= np.uint32(1274126177)
        q ^= q >> 16
        return (q & 65535).astype(np.float32)/65535
    out = np.zeros_like(x, dtype=np.float32)
    for dz in [0,1]:
        for dy in [0,1]:
            for dx in [0,1]:
                out += h(ix+dx,iy+dy,iz+dz)*(u if dx else 1-u)*(v if dy else 1-v)*(w if dz else 1-w)
    return out
def fractal(x,y,z,seed,base=3.,octaves=6):
    out = np.zeros_like(x)
    weight,total = 1.,0.
    for i in range(octaves):
        f = base*2.03**i
        out += weight*noise(x*f,y*f,z*f,seed+i*17)
        total += weight
        weight *= .56
    return out/total
def blank(): return Image.new("RGBA",(N,N))
def rgba(rgb, alpha):
    a = np.broadcast_to(np.asarray(alpha,dtype=np.float32),(N,N))
    pix = np.empty((N,N,4),dtype=np.uint8)
    pix[:,:,:3] = np.clip(np.asarray(rgb),0,255).astype(np.uint8)
    pix[:,:,3] = np.clip(a*255,0,255).astype(np.uint8)
    return Image.fromarray(pix)
def blend(a,b,t):
    t = np.clip(t,0,1)[...,None]
    return np.asarray(a)*(1-t)+np.asarray(b)*t
def colors(low,high,v): return blend(low,high,v)
def coord(p): return tuple(round(N/2+q*R) for q in p)
def coords(ps): return [coord(p) for p in ps]
def line(d,ps,c,width=1): d.line(coords(ps),fill=c,width=max(1,round(R*width)),joint="curve")
def poly(d,ps,c): d.polygon(coords(ps),fill=c)
def ellipse(d,center,rx,ry,c,outline=None,width=1):
    a=coord((center[0]-rx,center[1]-ry));b=coord((center[0]+rx,center[1]+ry))
    d.ellipse((a,b),fill=c,outline=outline,width=max(1,round(R*width)))
def disk(d,c,r,col): ellipse(d,c,r,r,col)
def ringpoints(rx,ry,angle,start=0,end=TAU,steps=160):
    ca,sa=math.cos(angle),math.sin(angle)
    return [(rx*math.cos(t)*ca-ry*math.sin(t)*sa,rx*math.cos(t)*sa+ry*math.sin(t)*ca)
            for t in np.linspace(start,end,steps)]
def metal_ring(img, color, size, angle, front=False, tech=False):
    a,b=(0,math.pi) if front else (math.pi,TAU)
    layer=blank();d=ImageDraw.Draw(layer)
    for i in range(32 if not tech else 12):
        t=i/(31 if not tech else 11)
        rr=size[0]*(.89+.23*t); ry=size[1]*(.89+.23*t)
        col=tuple(int(c*(.58+.36*math.sin(t*21)**2)) for c in color)+(100+int(70*math.sin(t*17)**2),)
        line(d,ringpoints(rr,ry,angle,a,b),col,.012 if not tech else .027)
    if tech:
        for i in range(20):
            t=a+(b-a)*i/20
            outer=ringpoints(size[0]*1.17,size[1]*1.17,angle,t,t+.044,2)
            inner=ringpoints(size[0]*.91,size[1]*.91,angle,t+.044,t,2)
            poly(d,outer+inner,(101,119,124,220))
            if i%4==0:
                tip=ringpoints(size[0]*1.32,size[1]*1.38,angle,t+.022,t+.022,1)[0]
                poly(d,[outer[0],tip,outer[-1]],(109,120,125,240))
            if i%3==0:
                line(d,ringpoints(size[0]*.97,size[1]*.97,angle,t,t+.11,10),(233,44,55,225),.016)
    img.alpha_composite(layer)
def debris(img,seed,count,inner,outer,color=(87,82,76),elong=.85,mask=None):
    rng=np.random.default_rng(seed)
    d=ImageDraw.Draw(img)
    for i in range(count):
        a=rng.uniform(0,TAU);r=rng.uniform(inner,outer)
        cx,cy=math.cos(a)*r,math.sin(a)*r*elong
        if mask and not mask(cx,cy): continue
        sz=rng.uniform(.012,.085 if count>25 else .13)
        p=[(cx+math.cos(t)*sz*rng.uniform(.58,1.12),cy+math.sin(t)*sz*rng.uniform(.65,1.15))
           for t in np.linspace(0,TAU,8,endpoint=False)]
        factor=rng.uniform(.55,1.35)
        c=tuple(int(min(255,v*factor)) for v in color)
        poly(d,p,c+(230,))
        poly(d,[p[0],p[1],(cx,cy),p[-1]],tuple(int(x*.56) for x in c)+(255,))
        line(d,[p[4],p[5],p[6]],tuple(min(255,int(x*1.35)) for x in c)+(180,),.005)
def rockmask(seed,shape=0):
    r=np.sqrt(X*X+Y*Y);a=np.arctan2(Y,X)
    limb=1+shape*(np.sin(a*3+seed)*.10+np.cos(a*7-seed)*.065+np.sin(a*13)*.035)
    return np.clip((limb-r)*R+.5,0,1)
def sphere(kind,seed,low,high,light=(-.62,-.52,.62),shape=0,ring=None):
    # Value noise on a sphere, multiple scales. The per-material maps below
    # produce terrain, cloud turbulence and ice cracks before directional shading.
    px,py,pz=X,Y,Z
    if shape:
        px,py=X/(1+shape*.03),Y/(1-shape*.14)
        pz=np.sqrt(np.maximum(0,1-px*px-py*py))
    broad=fractal(px,py,pz,seed,2.4,6)
    fine=fractal(px,py,pz,seed+21,15,4)
    warp=fractal(px,py,pz,seed+63,4.2,5)
    streak=fractal(px*.65,py*2.2,pz*.7,seed+84,4.7,5)
    rough=np.clip(.5+(broad-.5)*1.95+(fine-.5)*.8,0,1)
    color=colors(low,high,rough)
    emissive=np.zeros_like(color)
    if kind=="earth":
        land=fractal(px,py,pz,seed+3,2.6,7)
        ocean=colors((14,38,61),(44,104,151),rough)
        shore=colors((55,76,45),(160,143,100),np.clip((warp-.29)*2.1,0,1))
        color=blend(ocean,shore,np.clip((land-.50)*22,0,1))
        cloud=fractal(px+warp*.18,py,pz,seed+192,5.6,7)
        cloud=np.clip((cloud-.51)*5.5,0,.84)
        color=blend(color,(188,209,211),cloud)
        color=blend(color,(151,180,185),np.clip((abs(Y)-.79)*4,0,.75))
    elif kind in ("venus","jupiter","saturn","uranus","neptune"):
        if kind=="venus":
            f=np.clip((1-Y)*.43+(streak-.5)*1.2,0,1)
            color=colors((145,62,20),(254,231,173),f)
            bands=np.sin(18*py+warp*6+streak*4)
            color=blend(color,(255,239,191),np.clip((bands-.22)*.16,0,.18))
        elif kind=="jupiter":
            lat=py+warp*.14
            f=(np.sin(lat*23+np.sin(lat*11)*1.8+streak*2.1)*.52+np.sin(lat*48+warp*5)*.22+1)*.5
            color=colors((82,49,26),(185,148,104),np.clip(f*.82+rough*.18,0,1))
            oval=((X+.38)/.23)**2+((Y-.35)/.09)**2
            color=blend(color,colors((92,35,22),(182,89,48),warp),np.clip((1-oval)*3,0,.85))
        elif kind=="saturn":
            f=np.clip(.5+.18*np.sin(py*35+warp*1.7)+.09*np.sin(py*65+streak*4)+(rough-.5)*.56,0,1)
            color=colors((99,77,43),(219,190,126),f)
        elif kind=="uranus":
            f=np.clip((1-Y)*.42+(rough-.5)*1.15+.09*np.sin(py*25+warp*1.3),0,1)
            color=colors((28,81,120),(159,181,170),f)
        else:
            f=np.clip((streak-.40)*2.7+.17*np.sin(py*16+warp*4),0,1)
            color=colors((16,29,79),(62,122,184),f)
    elif kind=="europa":
        a=fractal(px,py,pz,seed+11,7,5)
        b=np.abs(np.sin((a+warp*.24)*21+X*3))
        fissure=np.clip((.09-b)*9,0,.65)
        color=blend(color,(63,42,29),fissure)
        color=blend(color,(232,214,177),np.clip((fine-.55)*2,0,.35))
    elif kind=="deimos":
        f=np.abs(np.sin((broad+warp*.32)*34+X*2))
        color=colors((22,13,16),(105,30,25),rough)
        hot=np.clip((.19-f)*5.5,0,.9)*np.clip((fine-.36)*3,0,1)
        emissive=hot[...,None]*np.array([182,47,5])
    elif kind=="fornax":
        ridges=np.abs(np.sin((broad+warp*.5)*28+Y*5))
        color=colors((11,16,19),(52,59,61),np.clip(rough*.7+ridges*.3,0,1))
    elif kind=="perita":
        cap=np.clip((-Y+.06+(broad-.5)*.44)*2.8,0,1)
        color=blend(color,colors((65,123,136),(188,230,218),fine),cap)
        emissive=cap[...,None]*np.array([5,12,16])
    else:
        # Projected basin scars with a narrow illuminated rim; this is procedural
        # texture, not geographical data. Mineral flecks add microdetail.
        rng=np.random.default_rng(seed+18)
        for cx,cy,rad in zip(rng.uniform(-.78,.78,27),rng.uniform(-.78,.78,27),rng.uniform(.045,.15,27)):
            if cx*cx+cy*cy>(1-rad)**2: continue
            d=np.sqrt((X-cx)**2+(Y-cy)**2)/rad
            basin=np.clip((1-d)*2.6,0,.45)
            lip=np.exp(-((d-.93)*12)**2)*.21
            color=blend(color,low,basin)
            color=blend(color,high,lip)
        if kind=="mercury":
            emissive=np.clip((fine-.72)*4,0,.3)[...,None]*np.array([146,70,10])
        if kind=="mars":
            color=blend(color,(58,26,23),np.clip((broad-.55)*4,0,.68))
    light=np.array(light);light=light/np.linalg.norm(light)
    illum=np.maximum(0,px*light[0]+py*light[1]+pz*light[2])
    if kind=="venus": illumination=.28+.76*illum**.68
    else: illumination=.11+.98*illum**.77
    limb=np.clip(1-pz,0,1)**4*np.maximum(illum,.12)
    strength=.26 if kind in ("earth","neptune","uranus","perita") else .07
    atmosphere=np.array([28,88,133]) if kind in ("earth","neptune","uranus","perita") else np.array([139,88,50])
    lit=color*illumination[...,None]*(.86+.25*fine[...,None])+emissive+limb[...,None]*atmosphere*strength
    alpha=rockmask(seed,shape)
    if kind=="lua":
        # Pieces missing, with the original armillary structure visible through cracks.
        missing=(X>.31+Y*.23+np.sin(Y*13)*.07)&(Y>-.19)&(Y<.64)&(X+Y>.78)
        alpha=np.where(missing,0,alpha)
    img=blank()
    if ring: metal_ring(img,*ring,front=False,tech=kind=="fornax")
    if kind=="ceres": debris(img,seed+9,72,1.03,1.41,(94,85,70),.9)
    if kind=="lua": debris(img,seed+12,25,.75,1.33,(105,105,117),.95,lambda x,y:x>.32 or y>.7)
    img.alpha_composite(rgba(lit,alpha))
    if ring: metal_ring(img,*ring,front=True,tech=kind=="fornax")
    if kind=="lua":
        d=ImageDraw.Draw(img)
        for rr in [1.01,1.07]:
            line(d,ringpoints(rr,rr*.91,0), (150,134,99,170),.018)
        line(d,ringpoints(1.13,.37,-.13),(138,122,89,195),.022)
        line(d,ringpoints(.35,1.18,-.12),(126,114,86,180),.024)
        for sign in [-1,1]:
            poly(d,[(sign*.05,-1.23),(sign*.15,-.91),(sign*.075,-.56),(sign*.02,-.58)],(161,143,107,225))
            poly(d,[(sign*.035,1.28),(sign*.15,.94),(sign*.07,.59),(sign*.025,.62)],(112,101,82,225))
        line(d,[(.03,-1.32),(.03,1.35)],(124,111,85,230),.023)
        line(d,[(-.98,.20),(.05,.17),(.97,.03)],(175,153,108,205),.018)
    elif kind=="deimos":
        d=ImageDraw.Draw(img);rng=np.random.default_rng(seed)
        for i in range(8):
            a=-.9+i*.26
            p=[]
            length=rng.uniform(.78,1.10)
            curl=rng.uniform(.08,.22)
            for t in np.linspace(0,1,55):
                p.append((.40+t*length-.10*t*t*math.sin(i),
                          .58*a+t*.61*a+math.sin(t*6.5+i)*curl*t))
            thickness=rng.uniform(.07,.14)
            for j in range(len(p)-1):
                f=j/(len(p)-1);width=thickness*(1-f)**1.35+.007
                line(d,p[j:j+2],(32,12,17,255),width*1.65)
                line(d,p[j:j+2],(114+int(45*math.sin(f*13+i)**2),22,14,240),width)
                if i%2==0: line(d,p[j:j+2],(236,53,8,170),max(.007,width*.25))
        for i in range(16):
            p=(rng.uniform(-.65,.64),rng.uniform(-.68,.64))
            if p[0]**2+p[1]**2<.77: disk(d,p,rng.uniform(.012,.045),(153,38,16,210))
    elif kind=="perita":
        d=ImageDraw.Draw(img)
        # Weathered ochre ceremonial standard against the cold upper cap.
        arc=[(.35*math.cos(t),-.10+.35*math.sin(t)) for t in np.linspace(math.pi,2*math.pi,45)]
        line(d,arc,(92,93,85,245),.08);line(d,arc,(186,167,119,205),.025)
        poly(d,[(-.22,-.13),(.23,-.13),(.18,.58),(0,.70),(-.19,.57)],(143,106,38,240))
        for i in range(12):
            x=-.215+i*.037
            line(d,[(x,-.12),(x+.012,.46),(x*.82,.59)],(96,68,31,110),.008)
        line(d,[(-.10,.10),(0,-.015),(.10,.10),(0,.27),(-.10,.10)],(222,198,123,230),.019)
        line(d,[(0,.02),(0,.46)],(222,198,123,230),.014)
    return img
def special(name):
    img=blank();d=ImageDraw.Draw(img)
    if name=="void":
        r=np.sqrt(X*X+Y*Y)
        n=fractal(X,Y,Z,101,7,5)
        mist=np.exp(-((r-.72-(n-.5)*.3)*5.9)**2)*n*.19
        lens=np.exp(-((X/1.04)**2+(Y/.18)**2)*2.2)
        core=np.exp(-((X/.72)**2+(Y/.037)**2)*2.4)
        alpha=np.clip(mist+lens*.68+core,0,1)
        color=blend((99,86,172),(236,230,255),np.clip(lens*.8+core,0,1))
        return rgba(color,alpha)
    if name=="eris-mortem":
        r=np.sqrt(X*X+Y*Y)
        n=fractal(X,Y,Z,77,4.8,6)
        mist=np.clip((n-.30)*1.5,0,.5)*np.exp(-((r-.75)*2.2)**2)*(1-np.clip((r-1.10)*2.7,0,1))
        img.alpha_composite(rgba(colors((16,36,39),(69,132,126),n),mist))
        debris(img,17,135,.20,1.34,(71,76,78),.90)
        d=ImageDraw.Draw(img)
        rng=np.random.default_rng(108)
        for _ in range(31):
            a=rng.uniform(0,TAU);r=rng.uniform(.55,1.37)
            p=(math.cos(a)*r,math.sin(a)*r*.9)
            line(d,[p,(p[0]+.018,p[1]-.027)],(102,224,202,210),.008)
        return img
    if name=="kuva-fortress":
        debris(img,37,36,.57,1.34,(68,58,54),1.0);d=ImageDraw.Draw(img)
        shape=[(-.83,-.69),(-.63,-.93),(-.35,-1.04),(.43,-1.05),(.83,-.74),(.70,-.31),(.49,-.12),(.39,.46),(.10,1.15),(-.14,.91),(-.47,.38),(-.53,-.01),(-.72,-.22)]
        poly(d,shape,(26,22,22,255))
        poly(d,[(-.68,-.63),(-.45,-.91),(.48,-.93),(.68,-.69),(.49,-.59),(-.35,-.65)],(95,75,60,255))
        for i in range(13):
            y=-.69+i*.127;w=.66*(1-i/15)
            poly(d,[(-w,y),(w,y+.05),(w*.84,y+.13),(-w*.8,y+.09)],(48+i%3*13,39+i%3*10,34+i%3*7,255))
            line(d,[(-w,y),(w,y+.05)],(126,91,67,180),.018)
            if i%2==0:
                line(d,[(-w*.62,y+.05),(-w*.23,y+.07)],(212,63,38,220),.016)
                line(d,[(w*.27,y+.07),(w*.70,y+.09)],(233,95,34,220),.012)
        for side in (-1,1):
            line(d,[(side*.65,-.65),(side*.96,-.38),(side*.97,.06),(side*1.1,.42)],(117,94,83,170),.018)
            poly(d,[(side*.47,-.25),(side*.73,.2),(side*.58,.55),(side*.27,.33)],(47,40,36,255))
        line(d,[(-.11,-.99),(.03,.16),(.1,1.13)],(91,75,67,190),.06)
        return img
    if name=="zariman":
        n=fractal(X,Y,Z,91,7,5)
        rift=np.exp(-((X+.47+(n-.5)*.24)/(.13+.05*n))**2)*np.clip((1.24-abs(Y))*4,0,1)
        img.alpha_composite(rgba(colors((38,91,111),(206,251,250),rift),rift*.86))
        d=ImageDraw.Draw(img)
        ps=[(-.41,-1.16),(-.17,-1.08),(.30,-.76),(.59,-.34),(.57,.34),(.31,.77),(-.16,1.1),(-.42,1.14),(-.12,.54),(-.09,-.54)]
        poly(d,ps,(29,37,39,255))
        for i in range(12):
            y=-1.+i*.18;w=.49*math.sqrt(max(0,1-y*y))
            poly(d,[(-.35,y),(.08+w,y+.06),(.17+w,y+.14),(-.26,y+.12)],(45+i%4*11,51+i%4*10,54+i%4*10,255))
            line(d,[(-.30,y),(.08+w,y+.06)],(121,132,130,220),.012)
            for j in range(5):
                p=(-.19+j*.095,y+.075)
                if p[0]<w+.12: disk(d,p,.009,(187,146,69,235))
        poly(d,[(.49,-.24),(.89,-.11),(1.01,.02),(.88,.16),(.48,.27)],(51,58,59,255))
        for y in [-.11,.02,.15]:
            line(d,[(.54,y),(.92,y+.015)],(123,143,142,220),.014)
        line(d,[(-.41,-1.13),(-.31,-.75),(-.25,-.36),(-.28,.01),(-.23,.41),(-.31,.80),(-.41,1.13)],(169,245,248,255),.025)
        return img
    if name=="hollvania":
        # NavNow-inspired original CRT street plan, no actual map or routes.
        n=fractal(X,Y,Z,678,3,5)
        border=(abs(X)<1.40)&(abs(Y)<.83)
        tint=colors((67,99,61),(118,150,95),n)
        scan=(.91+.09*np.cos(np.arange(N)*math.pi/1.5))[:,None,None]
        img.alpha_composite(rgba(tint*scan,border*.96))
        d=ImageDraw.Draw(img)
        for offset in np.arange(-2,2,.19):
            # Two tilted local street grids, fine black hairlines.
            line(d,[(max(-1.39,offset-.40),-.82),(min(1.39,offset+.38),.82)],(29,55,35,200),.012)
            line(d,[(-1.39,max(-.82,offset+.57)),(1.39,min(.82,offset-.50))],(29,55,35,190),.011)
        for route in [[(-1.38,.46),(-.95,.18),(-.52,-.04),(.12,-.36),(1.36,-.79)],
                      [(-.42,-.82),(-.21,-.37),(-.14,.04),(-.28,.46),(-.45,.81)],
                      [(.55,-.81),(.31,-.35),(.42,.04),(.66,.27),(.99,.53),(1.12,.81)],
                      [(-1.38,-.16),(-.96,.14),(-.69,.67),(-.59,.81)],
                      [(1.39,.14),(1.08,.38),(.91,.70),(.73,.81)]]:
            line(d,route,(22,42,24,255),.07)
        line(d,[(-1.39,-.82),(1.39,-.82),(1.39,.82),(-1.39,.82),(-1.39,-.82)],(105,134,94,210),.025)
        # Clip road strokes to the monitor viewport: no lines floating outside.
        arr=np.array(img)
        arr[:,:,3]=np.where(border,arr[:,:,3],0)
        return Image.fromarray(arr)
    if name=="duviri":
        n=fractal(X,Y,Z,202,5,6)
        radial=np.exp(-((X/.95)**2+((Y+.1)/.94)**2)*1.4)
        img.alpha_composite(rgba(colors((31,39,43),(115,111,127),n),radial*.63))
        d=ImageDraw.Draw(img)
        # Ornamental crown and stylised independent mask, not a copied character.
        poly(d,[(-.60,-.76),(-.38,-1.16),(-.10,-.82),(0,-1.28),(.10,-.82),(.38,-1.16),(.60,-.76),(.47,-.32),(0,.50),(-.47,-.32)],(109,104,85,218))
        poly(d,[(-.43,-.70),(-.18,-.47),(0,-.62),(.18,-.47),(.43,-.70),(.28,.11),(0,.49),(-.28,.11)],(36,51,53,240))
        for s in [-1,1]:
            line(d,[(s*.52,-.77),(s*.31,-.46),(s*.13,-.25),(0,.30)],(162,146,94,210),.024)
            poly(d,[(s*.38,-.39),(s*.15,-.22),(s*.19,-.12),(s*.42,-.25)],(193,194,163,220))
            line(d,[(s*.28,.04),(s*.13,.20),(0,.28)],(115,134,129,160),.02)
        # Thin arch suggests the menu's framed card language without pretending
        # to place individual activities or their character portraits.
        for center in [-.96,0,.96]:
            ps=[(center+.36*math.cos(t),.46+.47*math.sin(t)) for t in np.linspace(math.pi,2*math.pi,40)]
            line(d,ps,(142,120,79,180),.017)
        return img
    if name=="dark-refractory":
        n=fractal(X,Y,Z,219,5,6)
        haze=np.exp(-((X/.96)**2+(Y/.90)**2)*1.25)
        img.alpha_composite(rgba(colors((25,39,42),(89,92,81),n),haze*.7))
        d=ImageDraw.Draw(img)
        for cx,base,glow in [(-.75,(73,29,26,240),(212,107,62,220)),(.75,(29,47,62,235),(145,197,217,225))]:
            arch=[(cx+.41*math.cos(t),-.30+.52*math.sin(t)) for t in np.linspace(math.pi,2*math.pi,50)]
            ps=arch+[(cx+.41,.77),(cx-.41,.77)]
            poly(d,ps,base);line(d,arch+[(cx+.41,.77)],(142,124,91,230),.022)
            line(d,[(cx-.41,-.30),(cx-.41,.77),(cx+.41,.77)],(142,124,91,230),.022)
            for i in range(9):
                y=-.48+i*.13;w=.33*(i+1)/9
                poly(d,[(cx-w,y),(cx+w,y+.025),(cx+w*.77,y+.10),(cx-w*.77,y+.10)],glow[:3]+(60+i*10,))
            if cx>0:
                ellipse(d,(cx-.13,-.37),.12,.12,(163,218,222,230))
                ellipse(d,(cx+.16,-.48),.06,.06,(198,231,232,230))
        return img
    raise ValueError(name)
materials={
    "earth":("earth",11,(18,43,69),(90,135,166),(-.66,-.45,.72),0,None),
    "mercury":("mercury",2,(50,39,36),(164,127,87),(-.73,-.12,.58),0,None),
    "venus":("venus",13,(133,57,20),(245,219,161),(-.4,-.78,.69),0,None),
    "mars":("mars",47,(76,27,19),(202,98,57),(-.69,.46,.74),0,None),
    "lua":("lua",53,(39,39,46),(151,154,170),(-.68,-.2,.72),.16,None),
    "phobos":("phobos",89,(42,31,42),(141,112,105),(-.64,-.25,.78),1.0,None),
    "deimos":("deimos",79,(38,14,17),(143,43,25),(-.64,-.25,.68),.58,None),
    "ceres":("ceres",19,(39,37,37),(127,110,86),(-.65,-.32,.66),.20,None),
    "jupiter":("jupiter",70,(65,44,28),(189,143,100),(.54,.65,.71),0,None),
    "europa":("europa",23,(65,49,40),(220,190,139),(.75,-.10,.71),0,None),
    "saturn":("saturn",80,(88,58,32),(225,192,132),(.40,-.55,.65),0,((177,155,116),(1.36,.40),-.08)),
    "uranus":("uranus",69,(37,79,116),(164,194,185),(-.52,-.56,.74),0,((132,179,187),(1.32,.34),-1.22)),
    "neptune":("neptune",39,(15,26,65),(77,113,179),(-.61,-.54,.65),0,None),
    "pluto":("pluto",34,(36,31,45),(154,143,151),(-.83,-.30,.65),0,None),
    "sedna":("sedna",26,(43,30,24),(145,101,72),(-.64,-.55,.65),0,None),
    "fornax":("fornax",15,(10,14,18),(48,57,61),(-.58,-.38,.72),0,((151,165,172),(1.12,.75),-.44)),
    "perita":("perita",92,(51,48,41),(137,124,99),(-.20,-.77,.68),0,None),
    "unknown":("unknown",30,(43,53,58),(112,131,135),(-.6,-.4,.7),0,None)
}
specials=["eris-mortem","void","kuva-fortress","zariman","hollvania","duviri","dark-refractory"]
names=sys.argv[1:] or [*materials,*specials]
for name in names:
    img=sphere(*materials[name]) if name in materials else special(name)
    img.save(OUT/f"{name}.png",optimize=True)
    img.resize((96,96),Image.Resampling.LANCZOS).save(OUT/f"{name}-small.png",optimize=True)
print(f"Generated {len(names)} original region artworks, {sum(p.stat().st_size for p in OUT.glob('*.png')):,} bytes total")
