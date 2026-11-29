import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

export function MarkdownContent({ text, localLinks }: { text: string; localLinks?: ReadonlyMap<string, () => void> }) {
  return <div className="markdown-content">
    <Markdown skipHtml remarkPlugins={[remarkGfm]} components={{
      a: ({ children, href }) => {
        const open = href && localLinks?.get(href);
        if (open) return <button type="button" className="si-document-link" onClick={open}>{children}</button>;
        if (localLinks && !href?.match(/^(https?:|mailto:)/i)) return <span>{children}</span>;
        return <a href={href} target="_blank" rel="noopener noreferrer">{children}</a>;
      },
      img: ({ alt }) => alt ? <span>{alt}</span> : null,
      table: ({ children }) => <div className="markdown-table"><table>{children}</table></div>,
    }}>{text}</Markdown>
  </div>;
}