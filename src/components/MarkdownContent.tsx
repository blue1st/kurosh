import { useState } from "react";
import { Check, Copy, ExternalLink, Terminal } from "lucide-react";

interface MarkdownContentProps {
  markdown: string;
  onSendToTerminal?: (code: string) => void;
  onOpenExternalTerminal?: (code: string) => void;
}

function renderInlineMarkdown(text: string): React.ReactNode[] {
  const parts: React.ReactNode[] = [];
  const regex = /(`[^`]+`|\*\*[^*]+\*\*)/g;
  let lastIdx = 0;
  let match: RegExpExecArray | null;
  let key = 0;

  while ((match = regex.exec(text)) !== null) {
    if (match.index > lastIdx) {
      parts.push(text.slice(lastIdx, match.index));
    }
    const token = match[0];
    if (token.startsWith("`") && token.endsWith("`")) {
      parts.push(
        <code key={key++} className="md-inline-code">
          {token.slice(1, -1)}
        </code>
      );
    } else if (token.startsWith("**") && token.endsWith("**")) {
      parts.push(<strong key={key++}>{token.slice(2, -2)}</strong>);
    }
    lastIdx = match.index + token.length;
  }
  if (lastIdx < text.length) {
    parts.push(text.slice(lastIdx));
  }
  return parts;
}

function CodeBlock({
  lang,
  code,
  onSendToTerminal,
  onOpenExternalTerminal,
}: {
  lang: string;
  code: string;
  onSendToTerminal?: (code: string) => void;
  onOpenExternalTerminal?: (code: string) => void;
}) {
  const [copied, setCopied] = useState(false);
  const trimmed = code.trim();
  const isSingleOrShortShell =
    trimmed.length > 0 &&
    (lang === "" ||
      /^(sh|bash|zsh|shell|console|cmd|kubectl|gcloud)$/i.test(lang));

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(trimmed);
      setCopied(true);
      setTimeout(() => setCopied(false), 1600);
    } catch {
      // ignore clipboard errors
    }
  };

  return (
    <div className="md-code-block">
      <div className="md-code-bar">
        <span className="mono md-code-lang">{lang || "code"}</span>
        <div className="md-code-actions">
          <button
            type="button"
            className="md-code-btn"
            onClick={() => void handleCopy()}
            title="クリップボードにコピー"
          >
            {copied ? <Check size={11} color="var(--safe)" /> : <Copy size={11} />}
            <span>{copied ? "コピー済み" : "コピー"}</span>
          </button>
          {onSendToTerminal && isSingleOrShortShell && (
            <button
              type="button"
              className="md-code-btn"
              onClick={() => onSendToTerminal(trimmed)}
              title="セッションターミナルの入力欄へ貼る"
            >
              <Terminal size={11} />
              <span>ターミナルへ貼る</span>
            </button>
          )}
          {onOpenExternalTerminal && isSingleOrShortShell && (
            <button
              type="button"
              className="md-code-btn"
              onClick={() => onOpenExternalTerminal(trimmed)}
              title="macOS Terminal.app (対話 TTY) で開く"
            >
              <ExternalLink size={11} />
              <span>Terminal.app</span>
            </button>
          )}
        </div>
      </div>
      <pre className="md-code-pre">{code}</pre>
    </div>
  );
}

export function MarkdownContent({
  markdown,
  onSendToTerminal,
  onOpenExternalTerminal,
}: MarkdownContentProps) {
  const lines = markdown.replace(/\r\n/g, "\n").split("\n");
  const nodes: React.ReactNode[] = [];
  let i = 0;
  let key = 0;

  while (i < lines.length) {
    const line = lines[i];

    // Fenced code block
    const fenceMatch = line.trim().match(/^```([a-zA-Z0-9_-]*)$/);
    if (fenceMatch) {
      const lang = fenceMatch[1] || "";
      const codeLines: string[] = [];
      i += 1;
      while (i < lines.length && !lines[i].trim().startsWith("```")) {
        codeLines.push(lines[i]);
        i += 1;
      }
      if (i < lines.length) i += 1;
      nodes.push(
        <CodeBlock
          key={key++}
          lang={lang}
          code={codeLines.join("\n")}
          onSendToTerminal={onSendToTerminal}
          onOpenExternalTerminal={onOpenExternalTerminal}
        />
      );
      continue;
    }

    // Headings
    const hMatch = line.match(/^(#{1,4})\s+(.*)$/);
    if (hMatch) {
      const level = hMatch[1].length;
      const content = renderInlineMarkdown(hMatch[2]);
      if (level === 1) {
        nodes.push(<h1 key={key++} className="md-h1">{content}</h1>);
      } else if (level === 2) {
        nodes.push(<h2 key={key++} className="md-h2">{content}</h2>);
      } else {
        nodes.push(<h3 key={key++} className="md-h3">{content}</h3>);
      }
      i += 1;
      continue;
    }

    // Unordered list
    if (/^\s*[-*]\s+/.test(line)) {
      const items: React.ReactNode[] = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        const text = lines[i].replace(/^\s*[-*]\s+/, "");
        items.push(<li key={key++}>{renderInlineMarkdown(text)}</li>);
        i += 1;
      }
      nodes.push(<ul key={key++} className="md-list">{items}</ul>);
      continue;
    }

    // Ordered list
    if (/^\s*\d+\.\s+/.test(line)) {
      const items: React.ReactNode[] = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        const text = lines[i].replace(/^\s*\d+\.\s+/, "");
        items.push(<li key={key++}>{renderInlineMarkdown(text)}</li>);
        i += 1;
      }
      nodes.push(<ol key={key++} className="md-list">{items}</ol>);
      continue;
    }

    // Blockquote
    if (line.trim().startsWith("> ")) {
      const quoteLines: string[] = [];
      while (i < lines.length && lines[i].trim().startsWith("> ")) {
        quoteLines.push(lines[i].trim().slice(2));
        i += 1;
      }
      nodes.push(
        <blockquote key={key++} className="md-quote">
          {renderInlineMarkdown(quoteLines.join(" "))}
        </blockquote>
      );
      continue;
    }

    // Horizontal rule
    if (/^---+$/.test(line.trim())) {
      nodes.push(<hr key={key++} className="md-hr" />);
      i += 1;
      continue;
    }

    if (line.trim() === "") {
      i += 1;
      continue;
    }

    nodes.push(
      <p key={key++} className="md-p">
        {renderInlineMarkdown(line)}
      </p>
    );
    i += 1;
  }

  return <div className="md-preview">{nodes}</div>;
}
