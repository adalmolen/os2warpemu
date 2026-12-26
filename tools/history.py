"""Disassemble a WARPPC_HISTORY file (needs the capstone package).

usage: history.py FILE [LAST]"""
import sys
from capstone import CS_ARCH_X86, CS_MODE_16, CS_MODE_32, Cs

md = {"16": Cs(CS_ARCH_X86, CS_MODE_16), "32": Cs(CS_ARCH_X86, CS_MODE_32)}
last = int(sys.argv[2]) if len(sys.argv) > 2 else 200
for line in open(sys.argv[1]).readlines()[-last:]:
    f = line.split()
    r, s = f[3:11], f[11:17]
    ins = next(md[f[1]].disasm(bytes.fromhex(f[17]), int(f[0], 16)), None)
    text = f"{ins.mnemonic} {ins.op_str}" if ins else "db " + f[17]
    regs = " ".join(n + "=" + v.lstrip("0") for n, v in zip(("ax", "cx", "dx", "bx", "sp", "bp", "si", "di"), r))
    print(f"{s[1]}:{f[0]} {text:38} {regs} es={s[0]} ss={s[2]} ds={s[3]} fs={s[4]} fl={f[2]}")
