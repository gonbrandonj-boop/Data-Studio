# Independent cross-check (Python hashlib + pycryptodome) of the OpenSSL legacy encrypted-key files that neither
# `cryptography` nor pycryptodome's importer reads: PKCS#12 PBE (RFC 7292 appendix B.2 KDF) and PBES2 with DES-CBC.
import sys, hashlib, base64
from Crypto.Cipher import DES, DES3, ARC2, ARC4
from Crypto.Protocol.KDF import PBKDF2
from Crypto.Util.asn1 import DerSequence, DerObjectId, DerOctetString
from cryptography.hazmat.primitives import serialization as s
ref = s.load_pem_private_key(open('rsa2048_test_pkcs8.pem','rb').read(), None).private_bytes(s.Encoding.DER, s.PrivateFormat.PKCS8, s.NoEncryption())
pw = b'studio-test'
def der(f): return base64.b64decode(b''.join(l for l in open(f,'rb').read().splitlines() if not l.startswith(b'-----')))
def p12kdf(pw, salt, iters, ident, n):
    u, v = 20, 64
    P = (pw.decode() + '\0').encode('utf-16-be')
    D = bytes([ident]) * v
    S = (salt * ((v + len(salt) - 1)//len(salt) * v))[: v * ((len(salt)+v-1)//v)]
    Pp = (P * ((len(P)+v-1)//v * v))[: v * ((len(P)+v-1)//v)]
    I = bytearray(S + Pp); out = b''
    while len(out) < n:
        A = D + bytes(I)
        for _ in range(iters): A = hashlib.sha1(A).digest()
        out += A
        B = (A * (v//u + 1))[:v]; Bi = int.from_bytes(B,'big')
        for j in range(0, len(I), v):
            x = (int.from_bytes(I[j:j+v],'big') + Bi + 1) % (1 << (8*v))
            I[j:j+v] = x.to_bytes(v,'big')
    return out[:n]
def unpad(b): return b[:-b[-1]]
def parts(f):
    top = DerSequence().decode(der(f)); alg = DerSequence().decode(top[0]); data = DerOctetString().decode(top[1]).payload
    return DerObjectId().decode(alg[0]).value, alg, data
for f, (klen, cipher) in {'legacy_pbe_sha1_2des.pem': (16, '3des'), 'legacy_pbe_sha1_rc2_128.pem': (16, 'rc2'), 'legacy_pbe_sha1_rc4_40.pem': (5, 'rc4')}.items():
    oid, alg, data = parts(f)
    prm = DerSequence().decode(alg[1]); salt = DerOctetString().decode(prm[0]).payload; it = prm[1]
    key = p12kdf(pw, salt, it, 1, klen); iv = p12kdf(pw, salt, it, 2, 8)
    if cipher == '3des': pt = unpad(DES3.new(key + key[:8] if klen == 16 else key, DES3.MODE_CBC, iv).decrypt(data))
    elif cipher == 'rc2': pt = unpad(ARC2.new(key, ARC2.MODE_CBC, iv, effective_keylen=128).decrypt(data))
    else: pt = ARC4.new(key).decrypt(data)
    print(f, oid, it, pt == ref)
oid, alg, data = parts('legacy_pbes2_des_sha256.pem')
p = DerSequence().decode(alg[1]); kdf = DerSequence().decode(p[0]); kp = DerSequence().decode(kdf[1]); enc = DerSequence().decode(p[1])
salt = DerOctetString().decode(kp[0]).payload; it = kp[1]; iv = DerOctetString().decode(enc[1]).payload
from Crypto.Hash import SHA256
key = PBKDF2(pw, salt, 8, it, hmac_hash_module=SHA256)
print('legacy_pbes2_des_sha256.pem', it, unpad(DES.new(key, DES.MODE_CBC, iv).decrypt(data)) == ref)
