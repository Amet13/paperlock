# Example paper

A tiny project for trying paperlock. One number in `sections/more.tex` is stale on purpose.

```console
$ cd examples/paper
$ paperlock check main.tex
./sections/more.tex:1  stale-number  \pl{acc} says 90.5 but the results say 91.2. Run `paperlock fix`.
```

Fix it in place (the `\%` you wrote stays):

```console
$ paperlock fix main.tex
Updated 1 number(s).
```
