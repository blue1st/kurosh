import type { KuroshConfig, LlmProvider } from "./types";

export interface ProviderPreset {
  provider: LlmProvider;
  label: string;
  protocolLabel: string;
  base_url: string;
  model: string;
  keyPlaceholder: string;
  envVars: string[];
  local?: boolean;
}

export const LLM_PRESETS: ProviderPreset[] = [
  {
    provider: "gemini",
    label: "Gemini",
    protocolLabel: "Google Gemini API",
    base_url: "https://generativelanguage.googleapis.com/v1beta",
    model: "gemini-2.5-flash",
    keyPlaceholder: "AIza... (または環境変数 GEMINI_API_KEY)",
    envVars: ["GEMINI_API_KEY", "GOOGLE_API_KEY"],
  },
  {
    provider: "openai",
    label: "OpenAI",
    protocolLabel: "OpenAI API",
    base_url: "https://api.openai.com/v1",
    model: "gpt-4.1-mini",
    keyPlaceholder: "sk-... (または環境変数 OPENAI_API_KEY)",
    envVars: ["OPENAI_API_KEY"],
  },
  {
    provider: "anthropic",
    label: "Claude (Anthropic)",
    protocolLabel: "Anthropic Messages API",
    base_url: "https://api.anthropic.com/v1",
    model: "claude-sonnet-4-20250514",
    keyPlaceholder: "sk-ant-... (または環境変数 ANTHROPIC_API_KEY)",
    envVars: ["ANTHROPIC_API_KEY"],
  },
  {
    provider: "openrouter",
    label: "OpenRouter",
    protocolLabel: "OpenAI 互換 API",
    base_url: "https://openrouter.ai/api/v1",
    model: "anthropic/claude-sonnet-4",
    keyPlaceholder: "sk-or-... (または環境変数 OPENROUTER_API_KEY)",
    envVars: ["OPENROUTER_API_KEY"],
  },
  {
    provider: "groq",
    label: "Groq",
    protocolLabel: "OpenAI 互換 API",
    base_url: "https://api.groq.com/openai/v1",
    model: "llama-3.3-70b-versatile",
    keyPlaceholder: "gsk_... (または環境変数 GROQ_API_KEY)",
    envVars: ["GROQ_API_KEY"],
  },
  {
    provider: "deepseek",
    label: "DeepSeek",
    protocolLabel: "OpenAI 互換 API",
    base_url: "https://api.deepseek.com/v1",
    model: "deepseek-chat",
    keyPlaceholder: "sk-... (または環境変数 DEEPSEEK_API_KEY)",
    envVars: ["DEEPSEEK_API_KEY"],
  },
  {
    provider: "ollama",
    label: "Ollama (Local)",
    protocolLabel: "OpenAI 互換 API (Local)",
    base_url: "http://localhost:11434/v1",
    model: "qwen2.5-coder:14b",
    keyPlaceholder: "ローカル実行のため空欄可",
    envVars: [],
    local: true,
  },
  {
    provider: "lmstudio",
    label: "LM Studio (Local)",
    protocolLabel: "OpenAI 互換 API (Local)",
    base_url: "http://localhost:1234/v1",
    model: "local-model",
    keyPlaceholder: "ローカル実行のため空欄可",
    envVars: [],
    local: true,
  },
  {
    provider: "custom",
    label: "Custom",
    protocolLabel: "OpenAI 互換 API",
    base_url: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
    keyPlaceholder: "任意 (未入力時は環境変数 OPENAI_API_KEY)",
    envVars: ["OPENAI_API_KEY"],
  },
];

export function inferProvider(llm: KuroshConfig["llm"]): LlmProvider {
  if (llm.provider) return llm.provider;
  const u = (llm.base_url || "").toLowerCase();
  if (u.includes("generativelanguage.googleapis.com")) return "gemini";
  if (u.includes("api.anthropic.com")) return "anthropic";
  if (u.includes("openrouter.ai")) return "openrouter";
  if (u.includes("api.groq.com")) return "groq";
  if (u.includes("api.deepseek.com")) return "deepseek";
  if (u.includes("localhost:11434") || u.includes("127.0.0.1:11434")) return "ollama";
  if (u.includes("localhost:1234") || u.includes("127.0.0.1:1234")) return "lmstudio";
  if (u.includes("api.openai.com")) return "openai";
  return "custom";
}
