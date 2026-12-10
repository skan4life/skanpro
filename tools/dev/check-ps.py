#!/usr/bin/env python3
"""What can be said about a PowerShell script on a machine that has no
PowerShell (the cloud container): tools/pc/try-on-pc.ps1 and the scripts
under tools/ci are written here and run elsewhere.

    python3 tools/dev/check-ps.py tools/pc/try-on-pc.ps1 [more.ps1 ...]

Six things, each of which has cost a run before:
- brackets and quotes balance;
- the file is plain ASCII (Windows PowerShell 5.1 reads a script without
  a mark at its start in the computer's own code page);
- names. PowerShell does not tell capitals from small letters in the
  names of variables, a variable set outside every function is the
  script's ($script:name is the same one), and a function sees the
  variables of whoever called it before it sees the script's. So `$Notes`
  (a text) and `$script:notes` (a list) are one variable, and a function
  with a parameter `$touch` hides the script's `$Touch` from everything it
  calls. Both happened in one script (docs/TESTING.md, "Traps").
- "$name:" inside a double-quoted string, which PowerShell reads as a
  variable of the drive or scope "name" (and refuses the script when a
  space follows): ${name}: is meant;
- \" inside a double-quoted string, which ends the string there (the
  backtick is PowerShell's escape);
- the JavaScript a script carries for pages (a here-string that begins
  with "(function") parses, as far as `node --check` can say; and if a
  file note-taker.js lies beside the script, the script's $NoteTaker is
  that file to the letter (the file is the one tried against a Chromium,
  tools/pc/dev/harness.mjs).

It knows single- and double-quoted strings, backtick escapes, $( ) inside
strings, here-strings and # comments, and nothing more of the language:
what it reports is to be looked at, not taken as proven. Exit code 1 if
anything is reported that is not marked "note".
"""
import os
import re
import shutil
import subprocess
import sys
import tempfile

AUTOMATIC = {
    '_', 'null', 'true', 'false', 'args', 'error', 'input', 'this', 'matches', 'myinvocation',
    'psscriptroot', 'pscommandpath', 'lastexitcode', 'psversiontable', 'erroractionpreference',
    'executioncontext', 'host', 'pid', 'pwd', 'home', 'psitem', 'stacktrace', 'foreach', 'switch',
    'event', 'sender', 'ofs', 'psboundparameters', 'pscmdlet', 'profile', 'shellid', 'psculture',
    'psuiculture', 'nestedpromptlevel', 'confirmpreference', 'debugpreference', 'verbosepreference',
    'warningpreference', 'progresspreference', 'whatifpreference', 'informationpreference',
}


def classes(text):
    """One letter per character: c code, x code inside $( ) of a string,
    d the letters of a double-quoted string, s a single-quoted string or a
    here-string, # a comment. Or a line of words if the script does not
    balance."""
    kind = ['c'] * len(text)
    stack = []            # open brackets, each with its line
    modes = ['code']      # 'code' or 'dq'
    sub = []              # depth of the stack where a $( inside a string began
    i, line, n = 0, 1, len(text)

    def code_class():
        return 'x' if len(modes) > 1 else 'c'

    while i < n:
        ch = text[i]
        if ch == '\n':
            line += 1
        if modes[-1] == 'dq':
            kind[i] = 'd'
            if ch == '`':
                if i + 1 < n:
                    kind[i + 1] = 'd'
                i += 2
                continue
            if ch == '"':
                if i + 1 < n and text[i + 1] == '"':
                    kind[i + 1] = 'd'
                    i += 2
                    continue
                modes.pop()
            elif ch == '$' and i + 1 < n and text[i + 1] == '(':
                kind[i] = kind[i + 1] = 'x'
                stack.append(('$(', line))
                sub.append(len(stack))
                modes.append('code')
                i += 2
                continue
            i += 1
            continue
        here = code_class()
        kind[i] = here
        if ch == '`':
            if i + 1 < n:
                kind[i + 1] = here
            i += 2
            continue
        if ch == '#' and not (i > 0 and text[i - 1] == '<'):
            while i < n and text[i] != '\n':
                kind[i] = '#'
                i += 1
            continue
        if ch == '@' and (text.startswith("@'\n", i) or text.startswith("@'\r\n", i) or text.startswith('@"\n', i) or text.startswith('@"\r\n', i)):
            quote = text[i + 1]
            j = text.find("\n" + quote + "@", i + 2)
            if j < 0:
                return f"line {line}: a here-string never ends"
            for k in range(i, j + 3):
                kind[k] = 's'
            line += text.count('\n', i, j + 1)
            i = j + 3
            continue
        if ch == "'":
            j = i + 1
            while True:
                j = text.find("'", j)
                if j < 0:
                    return f"line {line}: a single-quoted string never ends"
                if j + 1 < n and text[j + 1] == "'":
                    j += 2
                    continue
                break
            for k in range(i, j + 1):
                kind[k] = 's'
            line += text.count('\n', i, j)
            i = j + 1
            continue
        if ch == '"':
            kind[i] = 'd'
            modes.append('dq')
            i += 1
            continue
        if ch in '([{':
            stack.append((ch, line))
        elif ch in ')]}':
            if not stack:
                return f"line {line}: {ch} closes nothing"
            opener, at = stack.pop()
            want = {'(': ')', '$(': ')', '[': ']', '{': '}'}[opener]
            if ch != want:
                return f"line {line}: {ch} closes {opener} of line {at}"
            if opener == '$(' and sub and sub[-1] == len(stack) + 1:
                sub.pop()
                modes.pop()
        i += 1
    if len(modes) > 1:
        return "a double-quoted string never ends"
    if stack:
        return f"{stack[-1][0]} of line {stack[-1][1]} is never closed"
    return kind


def masked(text, kind, keep):
    return ''.join(ch if (k in keep or ch == '\n') else ' ' for ch, k in zip(text, kind))


VARIABLE = re.compile(r'\$(?:(script|global|local|private|env|using|function|variable):)?(?:\{([^}]+)\}|([A-Za-z_][A-Za-z0-9_]*))')
ASSIGNED = re.compile(r'(?<![\w:`.])\$(?:(script|global|local|private):)?([A-Za-z_][A-Za-z0-9_]*)\s*(?:=(?!=)|\+=|-=|\*=|/=|\+\+|--)')
SEVERAL = re.compile(r'(?<![\w:`.])((?:\$[A-Za-z_][A-Za-z0-9_]*\s*,\s*)+\$[A-Za-z_][A-Za-z0-9_]*)\s*=(?!=)')
LOOPED = re.compile(r'\bforeach\s*\(\s*\$([A-Za-z_][A-Za-z0-9_]*)\s+in\b', re.I)
FUNCTION = re.compile(r'\bfunction\s+([A-Za-z_][\w-]*)\s*(\(|\{)', re.I)
PARAMS = re.compile(r'\bparam\s*\(', re.I)


def close_of(struct, at):
    """Where the bracket that opens at `at` closes (strings are blank in `struct`)."""
    pair = {'(': ')', '{': '}', '[': ']'}
    depth = 0
    for j in range(at, len(struct)):
        if struct[j] in pair:
            depth += 1
        elif struct[j] in pair.values():
            depth -= 1
            if depth == 0:
                return j
    return len(struct) - 1


def names_in_list(text):
    """The variables a list of parameters declares: each first variable after ( or a comma at depth 0."""
    found, depth, fresh = [], 0, True
    for m in re.finditer(r'[(\[{]|[)\]}]|,|\$([A-Za-z_][A-Za-z0-9_]*)', text):
        t = m.group(0)
        if t in '([{':
            depth += 1
        elif t in ')]}':
            depth -= 1
        elif t == ',':
            if depth == 0:
                fresh = True
        elif depth == 0 and fresh:
            found.append(m.group(1))
            fresh = False
    return found


def line_of(text, at):
    return text.count('\n', 0, at) + 1


def study(path):
    said = []          # (grave, words)
    raw = open(path, 'rb').read()
    odd = sum(1 for b in raw if b > 127)
    if odd:
        said.append((True, f"{odd} bytes outside ASCII"))
    text = raw.decode('utf-8', errors='replace')
    kind = classes(text)
    if isinstance(kind, str):
        return [(True, kind)]
    struct = masked(text, kind, 'c')        # for brackets and for where functions are
    code = masked(text, kind, 'cx')         # for assignments and calls
    reads = masked(text, kind, 'cxd')       # variables are read inside strings too

    functions = {}     # folded name -> dict
    for m in FUNCTION.finditer(struct):
        name = m.group(1)
        opener = m.end() - 1
        params = []
        if struct[opener] == '(':
            end = close_of(struct, opener)
            params = names_in_list(code[opener + 1:end])
            brace = struct.find('{', end)
        else:
            brace = opener
        stop = close_of(struct, brace)
        functions[name.lower()] = {'name': name, 'head': m.start(), 'from': brace, 'to': stop, 'line': line_of(text, m.start()), 'params': params}

    def owner(at):
        for f in functions.values():
            if f['head'] <= at <= f['to']:
                return f
        return None

    def set_here(part):
        """The names a piece of code sets without saying whose they are."""
        found = [m.group(2) for m in ASSIGNED.finditer(part) if not m.group(1)]
        for m in SEVERAL.finditer(part):
            found += re.findall(r'\$([A-Za-z_][A-Za-z0-9_]*)', m.group(1))
        found += [m.group(1) for m in LOOPED.finditer(part)]
        return [n for n in found if n.lower() not in AUTOMATIC]

    # What the script itself owns: set outside every function, or as $script:name anywhere.
    script = {}        # folded -> {spelling: first line}
    for m in ASSIGNED.finditer(code):
        scope, name = m.group(1), m.group(2)
        if name.lower() in AUTOMATIC:
            continue
        inside = owner(m.start())
        if (scope or '').lower() == 'script' or (inside is None and not scope):
            script.setdefault(name.lower(), {}).setdefault(name, line_of(text, m.start()))
    # (The script's own parameters, and those of a block of code that
    # stands outside every function.)
    for top in PARAMS.finditer(struct):
        if owner(top.start()) is not None:
            continue
        end = close_of(struct, top.end() - 1)
        for name in names_in_list(code[top.end():end]):
            script.setdefault(name.lower(), {}).setdefault(name, line_of(text, top.start()))
    for m in list(LOOPED.finditer(code)) + list(SEVERAL.finditer(code)):
        if owner(m.start()) is None:
            for name in re.findall(r'\$([A-Za-z_][A-Za-z0-9_]*)', m.group(0)):
                if name.lower() not in AUTOMATIC:
                    script.setdefault(name.lower(), {}).setdefault(name, line_of(text, m.start()))

    # State the functions keep for the script ($script:name changed inside a
    # function, such as the count of failures) set again plainly by the
    # script's own lines: at the script's level that is the same variable,
    # so the state is lost (run 71's "0 failed" with a FAIL in its log).
    kept = {}
    plain = {}
    for m in ASSIGNED.finditer(code):
        scope, name = m.group(1), m.group(2)
        inside = owner(m.start())
        if inside is not None and (scope or '').lower() == 'script':
            kept.setdefault(name.lower(), (inside['name'], line_of(text, m.start())))
        elif inside is None and not scope:
            plain.setdefault(name.lower(), []).append(line_of(text, m.start()))
    for folded, (who, at) in sorted(kept.items()):
        for line in plain.get(folded, []):
            said.append((True, f"line {line}: ${folded} is set at the script's level, where it is the $script:{folded} that {who} keeps (line {at}); give it another name"))

    for folded, spellings in sorted(script.items()):
        if len(spellings) > 1:
            where = ' and '.join(f"${s} (line {n})" for s, n in sorted(spellings.items(), key=lambda x: x[1]))
            said.append((True, f"one variable under two spellings, so the later one overwrites the earlier: {where}"))

    # Each function: what is its own, what it reads without saying whose, whom it calls.
    for f in functions.values():
        body = slice(f['from'], f['to'] + 1)
        own = {p.lower(): p for p in f['params']}
        for name in set_here(code[body]):
            own.setdefault(name.lower(), name)
        for m in PARAMS.finditer(struct[body]):
            end = close_of(struct, f['from'] + m.end() - 1)
            for name in names_in_list(code[f['from'] + m.end():end]):
                own.setdefault(name.lower(), name)
        f['own'] = own
        f['reads'] = {}
        for m in VARIABLE.finditer(reads[body]):
            if m.group(1):
                continue
            name = m.group(2) or m.group(3)
            if ':' not in name and name.lower() not in AUTOMATIC:
                f['reads'].setdefault(name.lower(), line_of(text, f['from'] + m.start()))
        f['calls'] = set()
        for other in functions.values():
            if re.search(r'(?<![\w$.:\-\]])' + re.escape(other['name']) + r'(?![\w:])', code[body], re.I):
                f['calls'].add(other['name'].lower())

    def reached(start):
        seen, todo = set(), [start]
        while todo:
            for callee in functions[todo.pop()]['calls']:
                if callee not in seen:
                    seen.add(callee)
                    todo.append(callee)
        return seen

    for key, f in sorted(functions.items(), key=lambda x: x[1]['line']):
        for folded, spelling in sorted(f['own'].items()):
            if folded not in script:
                continue
            theirs = '$' + sorted(script[folded].items(), key=lambda x: x[1])[0][0]
            hidden = []
            for callee in sorted(reached(key) - {key}):
                g = functions[callee]
                if folded in g['reads'] and folded not in g['own']:
                    hidden.append(f"{g['name']} (line {g['reads'][folded]})")
            if hidden:
                said.append((True, f"{f['name']} (line {f['line']}) has a variable ${spelling} of its own, which hides the script's {theirs} from what it calls: {', '.join(hidden)}"))
            else:
                said.append((False, f"note: {f['name']} (line {f['line']}) has a variable ${spelling} of its own with the name of the script's {theirs}; nothing it calls reads that one"))
        # A name nobody sets is most often a slip of the pen: it reads as nothing.
        for folded, at in sorted(f['reads'].items(), key=lambda x: x[1]):
            if folded not in f['own'] and folded not in script:
                said.append((True, f"{f['name']} reads a variable (line {at}, ${folded}) that neither it nor the script sets"))
    outside = {}
    for m in VARIABLE.finditer(reads):
        if m.group(1) or owner(m.start()) is not None:
            continue
        name = (m.group(2) or m.group(3)).lower()
        if ':' not in name and name not in AUTOMATIC and name not in script:
            outside.setdefault(name, line_of(text, m.start()))
    for name, at in sorted(outside.items(), key=lambda x: x[1]):
        said.append((True, f"the script reads a variable (line {at}, ${name}) that it never sets"))

    # "$name:" in a double-quoted string is a variable of the drive or scope
    # "name", not $name and a colon: PowerShell refuses the whole script when
    # a space follows (run 35 was lost to one). ${name}: says what is meant.
    quoted = masked(text, kind, 'd')
    for m in re.finditer(r'(?<!`)\$([A-Za-z_][A-Za-z0-9_]*):', quoted):
        if m.group(1).lower() not in {'script', 'global', 'local', 'private', 'using', 'env', 'variable', 'function', 'alias'}:
            said.append((True, f"line {line_of(text, m.start())}: \"${m.group(1)}:\" in a double-quoted string names a drive or scope; write ${{{m.group(1)}}}:"))

    # \" in a double-quoted string is no escape in PowerShell (the backtick
    # is): the quote ends the string and what follows is read as code. Run
    # 52 lost a check to one in a page's script (a selector's quotes).
    for i in range(1, len(text) - 1):
        if text[i] == '"' and text[i - 1] == '\\' and kind[i - 1] == 'd' and (text[i + 1].isalnum() or text[i + 1] in "/]'.=?"):
            said.append((True, f"line {line_of(text, i)}: \\\" ends the double-quoted string there; PowerShell escapes a quote with a backtick (`\")"))

    # The JavaScript it carries.
    carried = {m.group(1): m.group(2) for m in re.finditer(r"^\$([A-Za-z_][A-Za-z0-9_]*) = @'\r?\n(.*?)\r?\n'@", text, re.S | re.M)}
    pieces = {name: body for name, body in carried.items() if body.lstrip().startswith('(function')}
    node = shutil.which('node')
    if pieces and not node:
        said.append((False, f"note: no node on this machine: the {len(pieces)} pieces of JavaScript in it were not parsed"))
    elif pieces:
        with tempfile.TemporaryDirectory(prefix='check-ps-') as folder:
            for name, body in sorted(pieces.items()):
                piece = os.path.join(folder, name + '.js')
                with open(piece, 'w', encoding='utf-8') as out:
                    out.write('void ' + body.strip().rstrip(';') + ';\n')
                done = subprocess.run([node, '--check', piece], capture_output=True, text=True)
                if done.returncode != 0:
                    said.append((True, f"the JavaScript in ${name} does not parse: {done.stderr.strip().splitlines()[-1] if done.stderr.strip() else 'node said no'}"))
    beside = os.path.join(os.path.dirname(os.path.abspath(path)), 'note-taker.js')
    if os.path.exists(beside):
        tried = open(beside, encoding='utf-8').read().rstrip('\n')
        if 'NoteTaker' not in carried:
            said.append((True, "note-taker.js lies beside the script, and the script has no $NoteTaker"))
        elif carried['NoteTaker'].replace('\r\n', '\n') != tried:
            said.append((True, "$NoteTaker in the script is not note-taker.js to the letter: copy the file in again"))
    said.append((False, f"note: {len(pieces)} pieces of JavaScript in it" + (", each parses" if node and pieces else "")))
    return said


status = 0
for path in [a for a in sys.argv[1:] if not a.startswith('--')]:
    found = study(path)
    grave = [w for g, w in found if g]
    notes = [w for g, w in found if not g]
    print(f"{path}: {'balanced, plain ASCII, no clash of names' if not grave else str(len(grave)) + ' to look at'}")
    for w in grave:
        print('  ' + w)
    shared = [w for w in notes if 'of its own with the name' in w]
    for w in notes:
        if w not in shared or '--notes' in sys.argv:
            print('  ' + w)
    if shared and '--notes' not in sys.argv:
        print(f"  ({len(shared)} names that a function shares with the script without harm; --notes lists them)")
    status |= 1 if grave else 0
sys.exit(status)
