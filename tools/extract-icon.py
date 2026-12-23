# extracts the first icon group from a PE file as .ico
import struct,sys
b=open(sys.argv[1],'rb').read(); u=lambda f,o:struct.unpack_from('<'+f,b,o)
pe=u('I',0x3c)[0]; n=u('H',pe+6)[0]; so=u('H',pe+20)[0]; opt=pe+24
rs=u('I',opt+(112 if u('H',opt)[0]==0x20b else 96)+16)[0]
secs=[u('IIII',opt+so+40*i+8) for i in range(n)]
off=lambda r:next(r-va+p for vs,va,rsz,p in secs if va<=r<va+max(vs,rsz))
base=off(rs)
def ents(o): c=sum(u('HH',o+12)); return [u('II',o+16+8*i) for i in range(c)]
def leaf(o):
    while True:
        i,x=ents(o)[0]
        if x&0x80000000: o=base+(x&0x7fffffff)
        else: r,s=u('II',base+x); return b[off(r):off(r)+s]
T={i:base+(x&0x7fffffff) for i,x in ents(base)}
icons={i:leaf(base+(x&0x7fffffff)) for i,x in ents(T[3])}
g=leaf(T[14]); c=struct.unpack_from('<H',g,4)[0]; hd=g[:6]; o=6+16*c; dat=b''
for k in range(c):
    e=g[6+14*k:20+14*k]; d=icons[struct.unpack_from('<H',e,12)[0]]; hd+=e[:8]+struct.pack('<II',len(d),o+len(dat)); dat+=d
open(sys.argv[2],'wb').write(hd+dat)
