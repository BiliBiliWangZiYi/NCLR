"""Extract intermediary 1.21.1 ABI facts from the local vanilla client (no class loading).

Usage: python3 tools/fabric/behavior_abi.py client-intermediary.jar
Requires JDK 21 javap and the matching vanilla-classes report from StateReport.
"""
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2] / "port/hzr-export-models/src"


def disassemble(flags, *classes):
    return subprocess.check_output(
        ["javap", "-p", *flags, "-classpath", sys.argv[1], *classes], text=True
    )


def constant_shape(ops):
    """Only an entire straight-line numeric expression with a known factory."""
    if len(ops) == 1 and ops[0].startswith('invokestatic'):
        for name, value in (("1073", "empty"), ("1077", "full")):
            if f"net/minecraft/class_259.method_{name}:()Lnet/minecraft/class_265;" in ops[0]:
                return value
    if len(ops) != 7 or not ops[-1].startswith('invokestatic'):
        return None
    if not re.search(r'// Method (?:net/minecraft/class_2248\.)?method_9541:\(DDDDDD\)Lnet/minecraft/class_265;', ops[-1]):
        return None
    values = []
    for op in ops[:6]:
        if op in ("dconst_0", "dconst_1"):
            values.append(op[-1])
        else:
            match = re.search(r'^ldc2_w\s+.*// double (-?\d+(?:\.\d+)?)d$', op)
            if not match:
                return None
            values.append(match[1])
    return ",".join(values)


def declarations():
    classes = [row.split()[1].replace("/", ".") for row in
               (ROOT / "vanilla-classes-1.21.1.txt").read_text().splitlines()
               if row.startswith("class ")]
    channels = r'method_(?:9530|9549|9571|9584|25959|9505|9579)'
    for chunk in disassemble(["-c"], *classes).split('Compiled from '):
        owner = re.search(r'\bclass net\.minecraft\.(class_\d+)\b', chunk)
        if not owner:
            continue
        methods = re.findall(r' (' + channels + r')\(net.minecraft.class_2680,', chunk)
        if methods:
            yield "override " + owner[1] + " " + " ".join(sorted(set(methods)))
        bodies = re.split(r'\n(?=  \S)', chunk)
        fields = {}
        for body in bodies:
            if not body.startswith('  static {};'):
                continue
            ops = []
            for op in re.findall(r'^\s*\d+: (.*)$', body, re.M):
                if op.startswith('putstatic'):
                    field = re.search(r'// Field (field_\d+):Lnet/minecraft/class_265;', op)
                    if field:
                        value = constant_shape(ops)
                        fields[field[1]] = None if field[1] in fields else value
                    ops = []
                else:
                    ops.append(op)
        for field, shape in sorted(fields.items()):
            if shape:
                yield f"field {owner[1]} {field} {shape}"
        for body in bodies:
            method = re.search(r' class_265 (' + channels + r')\(net.minecraft.class_2680,',
                               body.splitlines()[0].replace("net.minecraft.class_265", "class_265"))
            if not method:
                continue
            ops = re.findall(r'^\s*\d+: (.*)$', body, re.M)
            if not ops or ops.pop() != "areturn":
                continue
            shape = constant_shape(ops)
            if len(ops) == 1 and ops[0].startswith('getstatic'):
                field = re.search(r'// Field (field_\d+):Lnet/minecraft/class_265;', ops[0])
                if field:
                    shape = fields.get(field[1])
            if shape:
                yield f"shape {owner[1]} {method[1]} {shape}"


def settings():
    text = disassemble(["-c", "-v"], "net.minecraft.class_2246")
    targets = {}
    for n, part in enumerate(re.split(r"\n  \d+: #", text.split("BootstrapMethods:")[-1])[1:]):
        ref = re.search(r'REF_invokeStatic net/minecraft/class_2246\.(method_\d+):', part)
        if ref:
            targets[str(n)] = ref[1]
    constants = dict(re.findall(
        r'int (method_\d+)\(net.minecraft.class_2680\);\s+descriptor:[^\n]+\s+flags:[^\n]+\s+Code:\s+stack=[^\n]+\s+'
        r'0: (?:iconst_|bipush\s+)(\d+)\s+\d+: ireturn', text))
    init = text.split('  static {};')[-1]
    start = 0
    for match in re.finditer(
            r'putstatic\s+#\d+\s+// Field (field_\d+):Lnet/minecraft/class_2248;', init):
        body, field = init[start:match.start()], match[1]
        start = match.end()
        names = re.findall(r'// String ([a-z0-9_/]+)\s*\n', body)
        if len(names) != 1:
            continue
        flags = "?"
        light = "?"
        if body.count('$class_2251.method_9637:') == 1 and " new " in body:
            flags = ("empty" if "$class_2251.method_9634:" in body else
                     "clear" if "$class_2251.method_22488:" in body else "solid")
            light = "0"
            if "$class_2251.method_9631:" in body:
                light = "?"
                lit = re.search(r'(?:bipush\s+|iconst_)(\d+)\s+\d+: invokestatic[^\n]*method_26107:', body)
                indy = re.search(r'InvokeDynamic #(\d+):applyAsInt:', body)
                if lit:
                    light = "lit=" + lit[1]
                elif indy:
                    light = constants.get(targets.get(indy[1]), "?")
        yield f"base {field} {names[0]} {flags} {light}"


if __name__ == '__main__':
    (ROOT / 'vanilla-behavior-1.21.1.txt').write_text(
        '\n'.join([*declarations(), *settings()]) + '\n')
