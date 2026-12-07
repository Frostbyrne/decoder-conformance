# Parse an FSE table description (RFC 8878 4.1.1) and report validity.
import sys
def parse(b, maxlog=6, maxsym=255):
    bitpos=0
    def peek(n):
        v=0
        for i in range(n):
            byte=bitpos+i
            v |= ((b[byte>>3]>>(byte&7))&1)<<i
        return v
    al=peek(4)+5; bitpos+=4
    if al>maxlog: return ('AL too large',al)
    remaining=(1<<al)+1; probs=[]; sym=0
    while remaining>1 and sym<=maxsym:
        mx=remaining  # values 0..remaining
        nb=mx.bit_length()
        lowthr=(1<<nb)-1-mx
        v=peek(nb-1)
        if v<lowthr:
            bitpos+=nb-1
        else:
            v=peek(nb)
            if v>=(1<<(nb-1)): v-=lowthr
            bitpos+=nb
        p=v-1
        remaining-= abs(p) if p!=0 else 0
        probs.append(p); sym+=1
        if p==0:
            while True:
                r=peek(2); bitpos+=2
                probs += [0]*r; sym+=r
                if r!=3: break
    return dict(al=al, probs=probs, nsym=len(probs), remaining=remaining, bytes=(bitpos+7)//8, sum=sum(abs(x) for x in probs))
b=open(sys.argv[1],'rb').read(); off=int(sys.argv[2])
print(parse(b[off:off+64]))

def build_table(al, probs):
    size=1<<al; sym=[None]*size; high=size-1
    for s,p in enumerate(probs):
        if p==-1: sym[high]=s; high-=1
    pos=0; step=(size>>1)+(size>>3)+3; mask=size-1
    for s,p in enumerate(probs):
        for _ in range(max(p,0)):
            sym[pos]=s
            pos=(pos+step)&mask
            while pos>high: pos=(pos+step)&mask
    nxt={s:(1 if p==-1 else p) for s,p in enumerate(probs)}
    tab=[]
    for st in range(size):
        s=sym[st]; x=nxt[s]; nxt[s]+=1
        nb=al-(x.bit_length()-1)
        base=(x<<nb)-size
        tab.append((s,nb,base))
    return tab

def huff_weights(b, off):
    hb=b[off]; data=b[off+1:off+1+hb]
    h=parse(data); al=h['al']; tab=build_table(al,h['probs'])
    stream=data[h['bytes']:]
    # backward bit reader
    last=stream[-1]; assert last!=0
    total=len(stream)*8-(8-(last.bit_length()-1))
    pos=total  # bits remaining
    bits=int.from_bytes(stream,'little')
    def read(n):
        nonlocal pos
        pos-=n
        if pos>=0: return (bits>>pos)&((1<<n)-1)
        # extra bits are zero
        avail=n+pos if n+pos>0 else 0
        v=(bits & ((1<<avail)-1)) << (n-avail) if avail>0 else 0
        return v
    s1=read(al); s2=read(al); out=[]
    while True:
        sy,nb,base=tab[s1]; out.append(sy); s1=base+read(nb)
        if pos<0: print("end pos",pos,"lastnb",nb); out.append(tab[s2][0]); break
        sy,nb,base=tab[s2]; out.append(sy); s2=base+read(nb)
        if pos<0: print("end pos",pos,"lastnb",nb); out.append(tab[s1][0]); break
        if len(out)>255: return ('too many',out)
    return out

def check_weights(w):
    tot=sum((1<<(x-1)) if x else 0 for x in w)
    if tot==0: return 'zero'
    p=1<<(tot.bit_length()); rest=p-tot
    return dict(n=len(w)+1, maxw=max(w), total=tot, maxbits=p.bit_length()-1, rest=rest, rest_pow2=(rest&(rest-1))==0)
if len(sys.argv)>3:
    w=huff_weights(b,off-1)
    print(len(w) if isinstance(w,list) else w, w)
    if isinstance(w,list): print(check_weights(w))
