import sys,os
def mk(path,pages,pad):
    o=[];add=lambda b:o.append(b)
    kids=' '.join(f'{4+2*i} 0 R' for i in range(pages))
    add(b'<< /Type /Catalog /Pages 2 0 R >>'); add(f'<< /Type /Pages /Kids [{kids}] /Count {pages} >>'.encode()); add(b'<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>')
    for i in range(pages):
        add(f'<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents {5+2*i} 0 R /Resources << /Font << /F1 3 0 R >> >> >>'.encode())
        s=f'BT /F1 24 Tf 72 700 Td (Page {i+1}) Tj ET\n'.encode()+b'%'+os.urandom(pad//pages//2).hex().encode()+b'\n'
        add(b'<< /Length %d >>\nstream\n'%len(s)+s+b'endstream')
    b=b'%PDF-1.4\n';off=[]
    for i,x in enumerate(o): off.append(len(b)); b+=b'%d 0 obj\n'%(i+1)+x+b'\nendobj\n'
    x=len(b); b+=b'xref\n0 %d\n0000000000 65535 f \n'%(len(o)+1)+b''.join(b'%010d 00000 n \n'%k for k in off)+b'trailer << /Size %d /Root 1 0 R >>\nstartxref\n%d\n%%%%EOF\n'%(len(o)+1,x)
    open(path,'wb').write(b)
mk('m1.pdf',65,1_500_000); mk('m20.pdf',65,20_000_000)
