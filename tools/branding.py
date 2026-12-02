"""Render Yasomi's original vector geometry to launcher assets using only stdlib.

Run from either Flutter repository with Python 3. No image downloads or copied icons.
The matching editable vector is assets/yasomi-mark.svg.
"""
from pathlib import Path
import math
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
SPARK = [(142,96),(147,109),(160,114),(147,119),(142,132),(137,119),(124,114),(137,109)]

def distance(x,y,ax,ay,bx,by):
    t=max(0,min(1,((x-ax)*(bx-ax)+(y-ay)*(by-ay))/((bx-ax)**2+(by-ay)**2)))
    return math.hypot(x-ax-t*(bx-ax),y-ay-t*(by-ay))

def inside(x,y,polygon):
    result=False
    previous=polygon[-1]
    for current in polygon:
        ax,ay=previous;bx,by=current
        if (ay>y)!=(by>y) and x<(bx-ax)*(y-ay)/(by-ay)+ax:
            result=not result
        previous=current
    return result

def pixel(x,y):
    # Rounded square signed-distance field.
    qx=abs(x-96)-44;qy=abs(y-96)-44
    d=math.hypot(max(qx,0),max(qy,0))+min(max(qx,qy),0)-48
    if d>0:return (0,0,0,0)
    color=(39,35,46,255) if d>-4 else (8,8,8,255)
    if min(distance(x,y,50,52,96,98),distance(x,y,96,98,142,52),distance(x,y,96,98,96,148))<=10:color=(139,92,246,255)
    if inside(x,y,SPARK):color=(192,132,252,255)
    if math.hypot(x-50,y-52)<=10:color=(167,139,250,255)
    return color

def png(size):
    data=bytearray()
    for y in range(size):
        data.append(0)
        for x in range(size):
            samples=[pixel((x+dx)*192/size,(y+dy)*192/size) for dx in (.25,.75) for dy in (.25,.75)]
            data.extend(round(sum(c[channel] for c in samples)/4) for channel in range(4))
    def chunk(name,payload):return struct.pack('>I',len(payload))+name+payload+struct.pack('>I',zlib.crc32(name+payload)&0xffffffff)
    return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>IIBBBBB',size,size,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(data,9))+chunk(b'IEND',b'')

def main():
    assets=ROOT/'assets';assets.mkdir(exist_ok=True)
    (assets/'yasomi-mark.png').write_bytes(png(256))
    if (ROOT/'windows').exists():
        sizes=[16,24,32,48,64,128,256];images=[png(n) for n in sizes];offset=6+16*len(sizes);entries=[]
        for size,image in zip(sizes,images):
            entries.append(struct.pack('<BBBBHHII',size%256,size%256,0,0,1,32,len(image),offset));offset+=len(image)
        (ROOT/'windows/runner/resources/app_icon.ico').write_bytes(struct.pack('<HHH',0,1,len(sizes))+b''.join(entries)+b''.join(images))
    if (ROOT/'android').exists():
        for density,size in [('mdpi',48),('hdpi',72),('xhdpi',96),('xxhdpi',144),('xxxhdpi',192)]:
            path=ROOT/f'android/app/src/main/res/mipmap-{density}/ic_launcher.png';path.parent.mkdir(parents=True,exist_ok=True);path.write_bytes(png(size))
    assert pixel(96,148)==(139,92,246,255)
    assert pixel(0,0)[3]==0
    print('Generated original Yasomi launcher assets')

if __name__=='__main__':main()
