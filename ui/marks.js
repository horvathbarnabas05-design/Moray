// Finds highlighted passages by their words, whatever white space lies between them, and colours
// them without changing the page. With `marks` it draws these; without, it tells what is selected.
marks => {
  const strip = text => text.replace(/\s+/g, '')
  const nodes = []
  let text = ''
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
  const read = () => {
    nodes.length = 0
    text = ''
    walk.currentNode = document.body
    for (let node; node = walk.nextNode();) {
      if (node.parentElement?.closest('script, style, noscript, textarea, select')) continue
      nodes.push([text.length, node])
      text += strip(node.data)
    }
  }
  read()

  if (!marks) {
    const selection = getSelection()
    if (!selection.rangeCount || selection.isCollapsed) return null
    const range = selection.getRangeAt(0), touched = nodes.filter(([, node]) => range.intersectsNode(node))
    if (!touched.length) return null
    const [first, last] = [touched[0], touched.at(-1)]
    const upTo = ([at, node], container, offset, otherwise) =>
      at + strip(node === container ? node.data.slice(0, offset) : otherwise).length
    const start = upTo(first, range.startContainer, range.startOffset, '')
    const end = upTo(last, range.endContainer, range.endOffset, last[1].data)
    if (start >= end) return null
    const quote = selection.toString().trim()
    selection.removeAllRanges() // it would cover the colour
    return { quote, exact: text.slice(start, end), before: text.slice(Math.max(0, start - 40), start), after: text.slice(end, end + 40) }
  }

  // The place of a character that is no white space.
  const place = at => {
    let low = 0, high = nodes.length - 1
    while (low < high) {
      const middle = (low + high + 1) >> 1
      if (nodes[middle][0] <= at) low = middle
      else high = middle - 1
    }
    const [start, node] = nodes[low]
    let left = at - start, index = 0
    for (; index < node.data.length; index++) if (/\S/.test(node.data[index]) && left-- === 0) break
    return [node, index]
  }
  const draw = () => {
    const ranges = []
    for (const { exact, before, after } of marks) {
      const around = text.indexOf(before + exact + after), start = around < 0 ? text.indexOf(exact) : around + before.length
      if (start < 0) continue
      const range = new Range, [last, index] = place(start + exact.length - 1)
      range.setStart(...place(start))
      range.setEnd(last, index + 1)
      ranges.push(range)
    }
    if (!CSS.highlights.has('moray')) {
      const sheet = new CSSStyleSheet
      sheet.replaceSync('::highlight(moray) { background-color: #ffd75e; color: #1b1722 }')
      document.adoptedStyleSheets.push(sheet)
    }
    CSS.highlights.set('moray', new Highlight(...ranges))
    return ranges.length === marks.length
  }
  // ponytail: a page that builds itself gets two more chances; one that redraws later loses them
  // until it is opened again. A MutationObserver if someone misses them.
  if (!draw()) for (const wait of [1000, 4000]) setTimeout(() => { read(); draw() }, wait)
}
