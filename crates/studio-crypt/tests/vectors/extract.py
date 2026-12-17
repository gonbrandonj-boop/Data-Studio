"""Filters OpenSSL's EVP test data (test/recipes/30-test_evp_data, master) into vector files for studio-crypt."""
import re, sys, os, collections
dl, out = sys.argv[1], sys.argv[2]
KEEP = ["Cipher", "CTSMode", "Operation", "Key", "IV", "AAD", "Tag", "Plaintext", "Ciphertext", "Result"]
def stanzas(path):
    cur, comments = [], []
    for line in open(path, encoding="utf-8"):
        line = line.rstrip("\n")
        if line.startswith("#"):
            continue
        if not line.strip():
            if cur: yield cur
            cur = []
            continue
        k, _, v = line.partition("=")
        cur.append((k.strip(), v.strip()))
    if cur: yield cur
def pick(path, pred):
    res = []
    for s in stanzas(os.path.join(dl, path)):
        d = dict(s)
        if "Cipher" not in d: continue
        if any(k in d for k in ("Ctrl", "Custom", "SetTagLate", "Availablein")): continue
        if d.get("Result", "CIPHERFINAL_ERROR") != "CIPHERFINAL_ERROR": continue
        if not pred(d["Cipher"].lower(), d): continue
        res.append([(k, v) for k, v in s if k in KEEP])
    return res
def write(name, header, sts):
    with open(os.path.join(out, name), "w", newline="\n") as f:
        f.write("".join(f"# {h}\n" for h in header) + "\n")
        for s in sts:
            f.write("".join(f"{k} = {v}\n" for k, v in s) + "\n")
    c = collections.Counter(dict(s)["Cipher"].lower() for s in sts)
    print(name, len(sts), dict(c))
src = "Filtered from OpenSSL test/recipes/30-test_evp_data/{} (https://github.com/openssl/openssl, master, 2026-12)."
write("sp800_38a.txt", [src.format("evpciph_aes_common.txt"), "ECB/CBC/CFB/OFB/CTR: NIST SP 800-38A appendix F and NIST AESAVS / FIPS-197 vectors."],
      pick("evpciph_aes_common.txt", lambda c, d: re.fullmatch(r"aes-\d+-(ecb|cbc|cfb|cfb8|ofb|ctr)", c) is not None))
write("gcm.txt", [src.format("evpciph_aes_common.txt"), "McGrew-Viega gcm-spec.pdf test cases 1-18, NIST CAVP GCMVS (1-byte IVs), BoringSSL",
      "aes_{128,256}_gcm_tests.txt and OpenSSL local tests (truncated tags). Result = CIPHERFINAL_ERROR: the tag must not check."],
      pick("evpciph_aes_common.txt", lambda c, d: re.fullmatch(r"aes-\d+-gcm", c) is not None))
ccm = pick("evpciph_aes_ccm_cavs.txt", lambda c, d: True)
# one vector per (key, nonce, aad, payload, tag) length combination keeps the file small
seen, sub = set(), []
for s in ccm:
    d = dict(s); k = (d["Cipher"].lower(), len(d.get("IV", "")), len(d.get("AAD", "")), len(d.get("Plaintext", "")), len(d.get("Tag", "")), "Result" in d)
    if k not in seen: seen.add(k); sub.append(s)
write("ccm.txt", [src.format("evpciph_aes_ccm_cavs.txt") + " NIST CAVP CCM test vectors (SP 800-38C),",
      "one per length combination. Result = CIPHERFINAL_ERROR: the tag must not check."], sub)
write("ocb.txt", [src.format("evpciph_aes_ocb.txt"), "RFC 7253 appendix A sample results, then OpenSSL vectors from the OCB reference implementation."],
      pick("evpciph_aes_ocb.txt", lambda c, d: True))
write("siv.txt", [src.format("evpciph_aes_siv.txt"), "RFC 5297 A.1 (and A.2 one-component form) then Wycheproof aes_siv_cmac_test.json (single AAD component)."],
      pick("evpciph_aes_siv.txt", lambda c, d: True))
write("gcm_siv.txt", [src.format("evpciph_aes_gcm_siv.txt"), "RFC 8452 appendix C, counter-wrap vectors and Wycheproof aes_gcm_siv_test.json."],
      pick("evpciph_aes_gcm_siv.txt", lambda c, d: "aes-192" not in c))
write("xts.txt", [src.format("evpciph_aes_common.txt"), "IEEE 1619-2007 appendix B vectors and OpenSSL length-coverage vectors."],
      pick("evpciph_aes_common.txt", lambda c, d: c.endswith("-xts") and d.get("Key","")[:len(d.get("Key",""))//2] != d.get("Key","")[len(d.get("Key",""))//2:]))
write("cts.txt", [src.format("evpciph_aes_cts.txt"), "RFC 3962 (CS3) and the same inputs as CS1/CS2. No CTSMode means CS1."],
      pick("evpciph_aes_cts.txt", lambda c, d: True))
