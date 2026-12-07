import sys
b=open(sys.argv[1],'rb').read()
i=0; n=0; sh=0
while True:
    x=b[i]; i+=1; n|=(x&0x7f)<<sh; sh+=7
    if x<128: break
print('ulen',n); out=0
while i<len(b):
    t=b[i]; k=t&3
    if k==0:
        l=t>>2
        if l<60: i+=1; l+=1
        else:
            nb=l-59; l=int.from_bytes(b[i+1:i+1+nb],'little')+1; i+=1+nb
        print(f'@{i} literal {l}'); i+=l; out+=l
    elif k==1:
        l=4+((t>>2)&7); off=((t>>5)<<8)|b[i+1]; i+=2; print(f'copy1 len {l} off {off} out {out}'); out+=l
    elif k==2:
        l=1+(t>>2); off=b[i+1]|b[i+2]<<8; i+=3; print(f'copy2 len {l} off {off} out {out}'); out+=l
    else:
        l=1+(t>>2); off=int.from_bytes(b[i+1:i+5],'little'); i+=5; print(f'copy4 len {l} off {off} out {out}'); out+=l
print('out',out,'end',i,len(b))
