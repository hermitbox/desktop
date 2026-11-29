/** Copy buttons (`data-copy-text`): "copied" only once the clipboard took the text; otherwise the
 * text is selected and the button says "copy by hand". The design system's bindCopy reports
 * "copied" either way, so these buttons use their own attribute and this handler. */
export function bindCopyText(root: HTMLElement) {
  for (const button of root.querySelectorAll<HTMLButtonElement>(
    '[data-copy-text]',
  )) {
    if (button.dataset.copyBound) continue
    button.dataset.copyBound = '1'
    button.addEventListener('click', async () => {
      const text = button.dataset.copyText ?? ''
      const label = button.querySelector('span') ?? button
      const old = label.textContent
      let said = 'copied'
      try {
        await navigator.clipboard.writeText(text)
        button.setAttribute('data-copied', '')
      } catch {
        said = 'copy by hand'
        const near = button.parentElement?.querySelector('code, q')
        if (near) window.getSelection()?.selectAllChildren(near)
      }
      label.textContent = said
      setTimeout(() => {
        button.removeAttribute('data-copied')
        label.textContent = old
      }, 2000)
    })
  }
}
