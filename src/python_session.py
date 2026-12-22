# Runs the Python lines you type in Velora one by one, so names you make stay (x = 5, then print(x)).
# Velora sends {"folder", "code"} on a line. A \x01 on both outputs says it's done, with your names after it.
import builtins, json, linecache, os, sys, textwrap, traceback

_out, _err = sys.stdout, sys.stderr
_pastes = 0
_names = {"__name__": "__main__", "__builtins__": builtins}
while _line := sys.stdin.readline():
    _job = json.loads(_line)
    try:
        os.chdir(_job["folder"])
        if "\n" in _job["code"]:  # pasted code: a name of its own, so an error can show its line
            _pastes += 1
            _file, _code = f"<paste {_pastes}>", textwrap.dedent(_job["code"]) + "\n"
            linecache.cache[_file] = (len(_code), None, _code.splitlines(True), _file)
            exec(compile(_code, _file, "exec"), _names)
        else:
            exec(compile(_job["code"] + "\n", "<you>", "single"), _names)
    except SystemExit:
        pass
    except BaseException as _error:
        _where = _error.__traceback__.tb_next
        if _where and (_where.tb_next or "\n" in _job["code"]):
            traceback.print_exception(type(_error), _error, _where, file=_err)
        else:  # a mistake in the line itself: "File <you>, line 1" would say nothing
            _text = "".join(traceback.format_exception_only(type(_error), _error))
            _err.write("".join(_part for _part in _text.splitlines(True) if 'File "<you>"' not in _part))
    sys.stdout, sys.stderr = _out, _err
    _err.write("\x01\n")
    _err.flush()
    _out.write("\x01" + " ".join(_name for _name in _names if not _name.startswith("__")) + "\n")
    _out.flush()
