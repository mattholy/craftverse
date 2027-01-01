<script setup lang="ts">
import { parseMarkdown, type RenderedNode } from '@mattholy/anymd/parser'
import { computed, h, type VNodeChild } from 'vue'

const props = defineProps<{ text: string; name?: string }>()
// Untrusted package descriptions may format text but never create active
// content. No URLs, directive attributes, raw HTML or tag names are forwarded.
const tags = new Map([
  ['paragraph', 'p'],
  ['emphasis', 'em'],
  ['strong', 'strong'],
  ['delete', 'del'],
  ['listItem', 'li'],
  ['blockquote', 'blockquote'],
  ['table', 'table'],
  ['tableRow', 'tr'],
  ['tableCell', 'td'],
  ['break', 'br'],
  ['thematicBreak', 'hr'],
])
const content = computed(() => {
  let budget = 8192
  function render(node: RenderedNode, depth = 0): VNodeChild {
    if (--budget < 0 || depth > 32) throw new RangeError()
    if (node.type === 'image') return node.alt ?? ''
    if (node.type === 'inlineCode') return h('code', node.value)
    if (node.type === 'code') return h('pre', [h('code', node.value)])
    if ('value' in node) return node.value
    const children =
      'children' in node ? node.children.map((child) => render(child, depth + 1)) : []
    if (node.type === 'heading') return h('h' + Math.min(node.depth + 2, 6), children)
    if (node.type === 'list')
      return node.ordered ? h('ol', { start: node.start }, children) : h('ul', children)
    const tag = tags.get(node.type)
    return tag ? h(tag, children) : children
  }
  try {
    const doc = parseMarkdown(props.text)
    // The server panel already displays the localized name above the description.
    // Keep authored section headings and the original export intact.
    if (doc.type === 'root') {
      const first = doc.children[0]
      if (first?.type === 'heading' && first.depth === 1 && first.children.length === 1) {
        const label = first.children[0]
        if (label?.type === 'text' && label.value === props.name)
          return render({ ...doc, children: doc.children.slice(1) })
      }
    }
    return render(doc)
  } catch {
    return props.text
  }
})
const Markdown = () => content.value
</script>
<template>
  <article class="description"><Markdown /></article>
</template>
<style scoped>
.description {
  text-align: left;
  overflow-wrap: anywhere;
  line-height: 1.6;
}
.description :deep(:is(h3, h4, h5, h6)) {
  margin: 1em 0 0.35em;
  font-size: 1.1em;
  font-weight: bold;
}
.description :deep(p) {
  margin-block: 0.4em;
}
.description :deep(:is(ol, ul)) {
  padding-inline-start: 1.6em;
  list-style: revert;
}
.description :deep(pre) {
  padding: 0.65em;
  overflow: auto;
  white-space: pre-wrap;
  background: #8882;
}
.description :deep(blockquote) {
  border-inline-start: 3px solid currentColor;
  margin-inline: 0;
  padding-inline: 1em;
}
.description :deep(td) {
  border: 1px solid #8888;
  padding: 0.25em 0.6em;
}
</style>
