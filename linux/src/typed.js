(() => {
  const typed = e => e.type === 'checkbox' || e.type === 'radio' ? e.checked !== e.defaultChecked : e.type !== 'hidden' && !!e.value && e.value !== e.defaultValue;
  const boxes = [...document.querySelectorAll('input, textarea')];
  const rich = document.activeElement?.isContentEditable;
  return boxes.some(typed) || rich ? 'yes' : 'no';
})()
