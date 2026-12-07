import sys
def parse(blk):
    i=0; out=bytearray(); seqs=[]
    while i<len(blk):
        tok=blk[i]; i+=1; ll=tok>>4
        if ll==15:
            while True:
                x=blk[i]; i+=1; ll+=x
                if x!=255: break
        lit_at=i; out+=blk[i:i+ll]; i+=ll
        if i>=len(blk): seqs.append(('last',lit_at-1,ll)); break
        off=blk[i]|blk[i+1]<<8; i+=2
        ml=(tok&15)
        if ml==15:
            while True:
                x=blk[i]; i+=1; ml+=x
                if x!=255: break
        ml+=4
        seqs.append(('seq',ll,off,ml,len(out)))
        for k in range(ml): out.append(out[-off])
    return seqs,len(out)
b=open(sys.argv[1],'rb').read(); s=int(sys.argv[2]); n=int(sys.argv[3])
seqs,L=parse(b[s:s+n]); print('outlen',L); [print(x) for x in seqs[-4:]]
