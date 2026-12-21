// The demo at the top of the page: the messages are the ones paperlock prints.
(() => {
  const $ = (id) => document.getElementById(id);
  const values = ['91.6', '92.3', '90.8'];
  let paper = '91.2';
  let next = 0;
  const line = (cls, text) => {
    const span = document.createElement('span');
    span.className = cls;
    span.textContent = text;
    return span;
  };
  const show = (fixed) => {
    const result = values[next];
    $('paper').textContent = paper;
    $('result').textContent = result;
    $('out').replaceChildren(
      fixed ? '$ paperlock fix main.tex\n' : '$ paperlock check main.tex\n',
      fixed
        ? line('good', 'Updated 1 number(s).')
        : line('bad', `main.tex:4  stale-number  \\pl{acc} says ${paper} but the results say ${result}. Run \`paperlock fix\`.`),
    );
    $('fix').disabled = fixed;
    $('rerun').disabled = !fixed;
  };
  $('fix').addEventListener('click', () => {
    paper = values[next];
    show(true);
  });
  $('rerun').addEventListener('click', () => {
    next = (next + 1) % values.length;
    show(false);
  });
  $('demo').hidden = false;
  show(false);
})();
