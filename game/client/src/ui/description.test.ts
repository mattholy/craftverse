// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { expect, it } from 'vitest'
import PackDescription from '../../../../shared/cvpack/PackDescription.vue'

it('renders structured offline descriptions without activating links, directives or HTML', async () => {
  const text = [
    '# Details',
    '- **Item** with a `slot`',
    '',
    '| First | Second |',
    '| --- | --- |',
    '| 1 | 2 |',
    '',
    '```sh',
    'test <file>',
    '```',
    '',
    '[Info](javascript:alert(1)) ![badge](https://example.org/a.png)',
    '',
    '<img src="https://example.org/b.png" onerror="alert(2)">',
    '',
    ':::note{onclick="alert(3)"}',
    'Hello',
    ':::',
  ].join('\n')
  const view = mount(PackDescription, { props: { text, name: 'Trail' } })
  expect(view.get('h3').text()).toBe('Details')
  expect(view.get('li strong').text()).toBe('Item')
  expect(view.get('li code').text()).toBe('slot')
  expect(view.get('pre code').text()).toBe('test <file>')
  expect(view.findAll('table tr')).toHaveLength(2)
  expect(view.text()).toContain('Info')
  expect(view.text()).toContain('badge')
  expect(view.find('img,a,script,[href],[src],[onclick],[onerror]').exists()).toBe(false)
  await view.setProps({ text: 'Next' })
  expect(view.text()).toBe('Next')
})

it('omits only a first heading that repeats the localized package name', async () => {
  const text = '# Trail\n\nContents\n\n## Trail'
  const view = mount(PackDescription, { props: { text, name: 'Trail' } })
  expect(view.find('h3').exists()).toBe(false)
  expect(view.get('h4').text()).toBe('Trail')
  expect(view.get('p').text()).toBe('Contents')
  await view.setProps({ name: 'Sac' })
  expect(view.get('h3').text()).toBe('Trail')
})
