# Walk zstd frame blocks; print the block/literals structure containing a given offset.
import sys
b=open(sys.argv[1],'rb').read(); target=int(sys.argv[2]) if len(sys.argv)>2 else -1
p=4; fhd=b[p]; p+=1
fcs_flag=fhd>>6; ss=(fhd>>5)&1; did=fhd&3
if not ss: p+=1
p+=[0,1,2,4][did]
p+=[1 if ss else 0,2,4,8][fcs_flag]
while p<len(b):
    h=b[p]|b[p+1]<<8|b[p+2]<<16; last=h&1; t=(h>>1)&3; sz=h>>3
    start=p+3
    if start<=target<start+(sz if t!=1 else 1):
        print('block at',p,'type',t,'size',sz,'last',last, 'target rel',target-start)
        if t==2:
            q=start; lh=b[q]; lt=lh&3; sf=(lh>>2)&3
            if lt in (2,3):
                if sf in (0,1): hl=3; v=int.from_bytes(b[q:q+3],'little'); rs=(v>>4)&0x3ff; cs=(v>>14)&0x3ff; ns=1 if sf==0 else 4
                elif sf==2: hl=4; v=int.from_bytes(b[q:q+4],'little'); rs=(v>>4)&0x3fff; cs=(v>>18)&0x3fff; ns=4
                else: hl=5; v=int.from_bytes(b[q:q+5],'little'); rs=(v>>4)&0x3ffff; cs=(v>>22)&0x3ffff; ns=4
                print(' literals type',lt,'streams',ns,'regen',rs,'comp',cs,'hdr',hl,'lit section',q,'..',q+hl+cs)
                tq=q+hl
                if lt==2:
                    hb=b[tq]; tl=1+(hb if hb<128 else (hb-127+1)//2)
                    print(' huff tree at',tq,'len',tl)
                    tq+=tl
                if ns==4:
                    j=[b[tq]|b[tq+1]<<8, b[tq+2]|b[tq+3]<<8, b[tq+4]|b[tq+5]<<8]
                    s0=tq+6; tot=q+hl+cs-s0; sizes=j+[tot-sum(j)]
                    o=s0
                    for i,s in enumerate(sizes):
                        print('  stream',i,'at',o,'size',s, '<-- target' if o<=target<o+s else '')
                        o+=s
                else: print('  single stream at',tq)
    p=start+(sz if t!=1 else 1)
    if last: break
print('end',p,'len',len(b))
