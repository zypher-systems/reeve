"""Write a test page: the window's index.html with Tauri's bridge stubbed
(stub.js) before app.js, and the tests (base.js, keys.js, settings.js, tests.js)
after areas.js.

usage: mkpage.py UI_DIR OUT_HTML
"""
import os
import sys

ui, out = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
here = os.path.dirname(os.path.abspath(__file__))
s = open(os.path.join(ui, "index.html")).read()
s = s.replace('href="style.css"', f'href="file://{ui}/style.css"')
s = s.replace('<script src="app.js"></script>', f'<script src="file://{here}/stub.js"></script>\n<script src="file://{ui}/app.js"></script>')
s = s.replace('<script src="areas.js"></script>', f'<script src="file://{ui}/areas.js"></script>\n<script src="file://{here}/base.js"></script>\n<script src="file://{here}/keys.js"></script>\n<script src="file://{here}/settings.js"></script>\n<script src="file://{here}/tests.js"></script>')
assert "tests.js" in s and "stub.js" in s, "index.html's script tags moved: update mkpage.py"
with open(out, "w") as f:
    f.write(s)
