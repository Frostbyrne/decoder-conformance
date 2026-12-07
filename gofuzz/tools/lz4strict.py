import sys
def check(blk, maxout):
    i=0; out=0; n=len(blk); issues=[]
    while True:
        if i>=n: issues.append(('ran off end',i)); break
        tok=blk[i]; i+=1; ll=tok>>4
        if ll==15:
            while True:
                if i>=n: return issues+[('eof in ll',i)],out
                x=blk[i]; i+=1; ll+=x
                if x!=255: break
        if i+ll>n: issues.append(('literals past end',i,ll)); break
        i+=ll; out+=ll
        if i==n:
            if ll<5 and out>=5: issues.append(('last literals <5',ll))
            break
        if i+2>n: issues.append(('eof in offset',i)); break
        off=blk[i]|blk[i+1]<<8; i+=2
        ml=tok&15
        if ml==15:
            while True:
                if i>=n: return issues+[('eof in ml',i)],out
                x=blk[i]; i+=1; ml+=x
                if x!=255: break
        ml+=4
        if off==0 or off>out: issues.append(('bad offset',off,out,i))
        out+=ml
        if out>maxout: issues.append(('out>max',out)); break
    return issues,out
b=open(sys.argv[1],'rb').read()
p=7  # after FLG BD HC (no content size assumed)
flg=b[4]; p=6+(8 if flg&8 else 0)+1
bmax={4:65536,5:262144,6:1<<20,7:4<<20}[(b[5]>>4)&7]
k=0
while p+4<=len(b):
    sz=int.from_bytes(b[p:p+4],'little'); p+=4
    if sz==0: print('endmark at',p-4); break
    unc=sz>>31; sz&=0x7fffffff
    blk=b[p:p+sz]
    if not unc:
        iss,out=check(blk,bmax)
        print('block',k,'at',p,'size',sz,'out',out,'issues',iss[:5])
    else: print('block',k,'uncompressed',sz)
    p+=sz+(4 if flg&0x10 else 0); k+=1
