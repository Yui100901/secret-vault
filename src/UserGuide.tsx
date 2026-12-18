import { useMemo, useState, type ReactNode } from 'react'
import { BookOpen, ChevronLeft, ChevronRight } from 'lucide-react'
import { useLanguage } from './i18n'
import { Modal } from './ui'
import chinese from '../docs/user-guide.md?raw'
import english from '../docs/user-guide.en.md?raw'
import example from '../docs/desktop.png'
import './userGuide.css'

export function GuideButton({ open, disabled }: { open: () => void; disabled: boolean }) {
  const { t } = useLanguage()
  return <button type="button" className="guide-link ghost" disabled={disabled} onClick={open}>
    <BookOpen size={16} aria-hidden="true" />{t.userGuide}
  </button>
}

// Keep the repository guides and the offline reader on the same source.
// The opening title and GitHub navigation are replaced by the dialog controls.
function chapters(source: string) {
  return source.replace(/\r/g, '').split(/^## /m).slice(1).map(section => {
    const [title, ...blocks] = section.trim().split(/\n\n+/)
    return { title, blocks, id: '#' + title.toLowerCase().replaceAll(' ', '-') }
  })
}

type Jump = (anchor: string) => void

// Only render the formatting used in our two guides. No HTML, remote
// images, new WebView navigation or calls to native vault commands.
function inline(text: string, jump: Jump): ReactNode {
  return text.split(/(\*\*[^*]+\*\*|`[^`]+`|\[[^\]]+\]\([^)]+\))/g).map((part, i) => {
    if (part.startsWith('**')) return <strong key={i}>{inline(part.slice(2, -2), jump)}</strong>
    if (part.startsWith('`')) return <code key={i}>{part.slice(1, -1)}</code>
    const link = part.match(/^\[([^\]]+)\]\(([^)]+)\)$/)
    if (!link) return part
    if (!link[2].startsWith('#')) return link[1]
    return <button type="button" className="guide-jump" key={i} onClick={() => jump(link[2])}>
      {link[1]}
    </button>
  })
}

function block(text: string, jump: Jump) {
  if (text.startsWith('### ')) return <h4>{inline(text.slice(4), jump)}</h4>
  const image = text.match(/^!\[([^\]]*)\]\(desktop\.png\)$/)
  if (image) return <img src={example} alt={image[1]} loading="lazy" />
  const lines = text.split('\n')
  if (text.startsWith('|')) {
    const [headers, , ...rows] = lines.map(line => line.slice(1, -1).split('|').map(s => s.trim()))
    return <table>
      <thead><tr>{headers.map(h => <th key={h} scope="col">{h}</th>)}</tr></thead>
      <tbody>{rows.map((row, i) => <tr key={i}>{row.map((cell, j) =>
        <td key={j} data-label={headers[j]}>{inline(cell, jump)}</td>
      )}</tr>)}</tbody>
    </table>
  }
  if (/^(-|\d+\.) /.test(text)) {
    const List = text.startsWith('-') ? 'ul' : 'ol'
    return <List>{lines.map((line, i) =>
      <li key={i}>{inline(line.replace(/^(-|\d+\.) /, ''), jump)}</li>
    )}</List>
  }
  return <p>{inline(text, jump)}</p>
}

export function UserGuide({ close }: { close: () => void }) {
  const { locale, t } = useLanguage()
  const sections = useMemo(() => chapters(locale === 'en' ? english : chinese), [locale])
  const [index, select] = useState(0)
  const chapter = sections[index]
  function jump(anchor: string) {
    const target = sections.findIndex(s => s.id === anchor)
    if (target >= 0) select(target)
  }
  return <Modal large title={t.userGuide} onClose={close}>
    <div className="guide-nav">
      <select data-initial aria-label={t.guideChapter} value={index} onChange={e => select(Number(e.target.value))}>
        {sections.map(({ title }, i) => <option value={i} key={title}>{i + 1}. {title}</option>)}
      </select>
      <button type="button" className="icon" aria-label={t.previousChapter} title={t.previousChapter}
        disabled={index === 0} onClick={() => select(index - 1)}><ChevronLeft size={18} /></button>
      <button type="button" className="icon" aria-label={t.nextChapter} title={t.nextChapter}
        disabled={index === sections.length - 1} onClick={() => select(index + 1)}><ChevronRight size={18} /></button>
    </div>
    <article key={chapter.id} className="guide-text" lang={locale} tabIndex={0} aria-label={chapter.title}>
      <h3>{chapter.title}</h3>
      {chapter.blocks.map((text, i) => <div key={i}>{block(text, jump)}</div>)}
    </article>
  </Modal>
}
