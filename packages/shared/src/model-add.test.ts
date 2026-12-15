import { describe, expect, it } from "vitest";
import { MOCK_MODELS_ROOT, MOCK_TERMS_PAGES, MockBackend } from "./mock-backend";
import { type ModelAddView, type UiEvent, defaultEngineSettings } from "./schema";

function modelAdd(backend: MockBackend): ModelAddView {
  return backend.peek().model_add;
}

describe("MockBackend adding models from a link or path (docs/dictation.md §10.11)", () => {
  it("previews every source kind and model family with metadata only", async () => {
    const backend = new MockBackend();
    const events: UiEvent[] = [];
    backend.on((event) => events.push(event));

    await backend.invoke("model_source_preview", { source: "   " });
    expect(modelAdd(backend).status.kind).toBe("failed");
    await backend.invoke("model_source_preview", { source: "https://example.test/invalid" });
    expect(modelAdd(backend).status.kind).toBe("failed");

    const kinds: string[] = [];
    for (const source of [
      "https://github.com/o/r/tree/main/models",
      "https://github.com/o/r/blob/main/models/fa.tzf.gz",
      "https://huggingface.co/o/r/tree/main/models",
      "https://huggingface.co/o/r/blob/main/fa.tzf.gz",
      "https://example.test/fa.tzf.gz",
      "C:\\models\\fa.tzf.gz",
      "C:\\models\\tiny",
    ]) {
      await backend.invoke("model_source_preview", { source });
      expect(modelAdd(backend).status.kind).toBe("previewed");
      expect(modelAdd(backend).source).toBe(source);
      const preview = modelAdd(backend).preview;
      expect(preview?.source).toBe(source);
      if (preview !== undefined) kinds.push(preview.kind);
    }
    expect(kinds).toEqual([
      "github_folder",
      "github_file",
      "huggingface_folder",
      "huggingface_file",
      "url",
      "local_file",
      "local_folder",
    ]);

    await backend.invoke("model_source_preview", {
      source: "https://github.com/o/r/tree/main/models",
    });
    const folder = modelAdd(backend).preview;
    expect(folder?.candidates.map((c) => [c.key, c.name])).toEqual([
      ["fa.tzf.gz", "TinyASR fa"],
      ["en-fa.tzf.gz", "TinyASR en-fa"],
    ]);
    expect(folder?.candidates[0]?.dependencies.map((d) => d.name)).toEqual(["silero_vad.onnx.gz"]);

    await backend.invoke("model_source_preview", { source: "C:\\models\\medasr-Q8_0.gguf" });
    const medasr = modelAdd(backend).preview?.candidates[0];
    expect(medasr).toMatchObject({
      key: "medasr-Q8_0.gguf",
      engine: "transcribe_cpp",
      tier: "medical",
      terms: { kind: "hai_def", accepted: false },
      dependencies: [],
    });

    await backend.invoke("model_source_preview", { source: "C:\\models\\model.int8.onnx" });
    const onnx = modelAdd(backend).preview?.candidates[0];
    expect(onnx?.engine).toBe("sense_voice");
    expect(onnx?.engine_options).toEqual(["sense_voice", "paraformer"]);
    expect(onnx?.files.map((f) => f.name)).toEqual(["model.int8.onnx", "tokens.txt"]);

    await backend.invoke("model_source_preview", {
      source: "C:\\models\\zipformer-stream-zh-en",
    });
    const zipformer = modelAdd(backend).preview?.candidates[0];
    expect(zipformer).toMatchObject({
      engine: "zipformer_streaming",
      tier: "streaming",
      capabilities: ["streaming"],
      dependencies: [],
    });
    expect(zipformer?.files.map((f) => f.name)).toEqual([
      "encoder.int8.onnx",
      "decoder.onnx",
      "joiner.int8.onnx",
      "tokens.txt",
    ]);

    const statuses = events
      .filter((event) => event.type === "model_add")
      .map((event) => event.status.kind);
    expect(statuses.slice(0, 3)).toEqual(["failed", "previewing", "failed"]);
    expect(statuses.slice(3, 5)).toEqual(["previewing", "previewed"]);
    backend.destroy();
  });

  it("installs a previewed candidate, recognises a duplicate and refuses unagreed terms", async () => {
    const backend = new MockBackend({ now: () => 1_700_000_000_000 });
    const events: UiEvent[] = [];
    backend.on((event) => events.push(event));

    // Nothing is previewed yet: install and cancel do nothing.
    await backend.invoke("model_source_install", { candidate: "fa.tzf.gz", acceptTerms: false });
    await backend.invoke("model_source_cancel");
    expect(modelAdd(backend).status.kind).toBe("idle");

    await backend.invoke("model_source_preview", { source: "C:\\models\\fa.tzf.gz" });
    await backend.invoke("model_source_cancel");
    expect(modelAdd(backend).status.kind).toBe("previewed");
    // A candidate name the preview does not offer leaves the state alone.
    await backend.invoke("model_source_install", { candidate: "missing", acceptTerms: false });
    expect(modelAdd(backend).status.kind).toBe("previewed");

    await backend.invoke("model_source_install", { candidate: "fa.tzf.gz", acceptTerms: false });
    expect(modelAdd(backend).status).toEqual({ kind: "installed", id: "fa" });
    expect(modelAdd(backend).installed_id).toBe("fa");
    const installed = backend.peek().models.find((m) => m.id === "fa");
    expect(installed).toMatchObject({
      name: "TinyASR fa",
      engine: "tiny_asr",
      state: { kind: "installed", path: `${MOCK_MODELS_ROOT}/fa` },
      active: false,
    });
    expect(
      events.filter((event) => event.type === "model_add").map((event) => event.status.kind),
    ).toEqual(["previewing", "previewed", "installing", "installing", "installed"]);

    // The same source again names the installed model instead of offering a second copy.
    await backend.invoke("model_source_preview", { source: "C:\\models\\fa.tzf.gz" });
    expect(modelAdd(backend).preview?.candidates[0]?.existing_id).toBe("fa");

    // A model under terms needs the agreement; once installed its agreement shows in a new preview.
    await backend.invoke("model_source_preview", { source: "C:\\models\\medasr-Q8_0.gguf" });
    await backend.invoke("model_source_install", {
      candidate: "medasr-Q8_0.gguf",
      acceptTerms: false,
    });
    expect(modelAdd(backend).status.kind).toBe("failed");
    await backend.invoke("model_source_preview", { source: "C:\\models\\medasr-Q8_0.gguf" });
    await backend.invoke("model_source_install", {
      candidate: "medasr-Q8_0.gguf",
      acceptTerms: true,
    });
    expect(modelAdd(backend).status).toEqual({ kind: "installed", id: "medasr-q8-0" });
    expect(backend.peek().models.find((m) => m.id === "medasr-q8-0")?.terms).toEqual({
      kind: "hai_def",
      accepted: true,
    });
    await backend.invoke("model_source_preview", { source: "C:\\models\\medasr-Q8_0.gguf" });
    expect(modelAdd(backend).preview?.candidates[0]).toMatchObject({
      existing_id: "medasr-q8-0",
      terms: { kind: "hai_def", accepted: true },
    });

    // ONNX family choice and streaming preview model install with the chosen engine.
    await backend.invoke("model_source_preview", { source: "C:\\models\\model.int8.onnx" });
    await backend.invoke("model_source_install", {
      candidate: "model.int8.onnx",
      engine: "paraformer",
      acceptTerms: false,
    });
    expect(modelAdd(backend).status).toEqual({ kind: "installed", id: "model" });
    expect(backend.peek().models.find((m) => m.id === "model")?.engine).toBe("paraformer");

    await backend.invoke("model_source_preview", { source: "C:\\models\\zipformer-stream-zh-en" });
    await backend.invoke("model_source_install", {
      candidate: "encoder.int8.onnx",
      engine: "unknown",
      acceptTerms: false,
    });
    expect(modelAdd(backend).status).toEqual({ kind: "installed", id: "encoder" });
    expect(backend.peek().models.find((m) => m.id === "encoder")).toMatchObject({
      engine: "zipformer_streaming",
      capabilities: ["streaming"],
    });
    backend.destroy();
  });

  it("accepts only a streaming-only model as the preview model and opens source terms pages", async () => {
    const backend = new MockBackend();
    const errors: string[] = [];
    backend.on((event) => {
      if (event.type === "error") errors.push(event.message);
    });
    const base = defaultEngineSettings();
    // An unknown or a dictation model is refused for live preview.
    await backend.invoke("settings_set_engines", {
      engines: { ...base, local_preview_model: "missing" },
    });
    await backend.invoke("settings_set_engines", {
      engines: { ...base, local_preview_model: "sense-voice-small" },
    });
    expect(errors).toHaveLength(2);
    expect(errors.every((message) => message.includes("local_preview_model"))).toBe(true);
    expect(backend.peek().settings.engines.local_preview_model).toBeUndefined();

    // The streaming-only model is accepted, and the user's dictation model stays untouched.
    await backend.invoke("settings_set_engines", {
      engines: {
        ...base,
        asr_provider: "local",
        local_model: "sense-voice-small",
        local_preview_model: "zipformer-stream-zh-en",
      },
    });
    expect(backend.peek().settings.engines.local_model).toBe("sense-voice-small");
    expect(backend.peek().settings.engines.local_preview_model).toBe("zipformer-stream-zh-en");

    await backend.modelTermsSourceOpen("hai_def", "terms");
    await backend.modelTermsSourceOpen("hai_def", "policy");
    expect(backend.modelTermsOpened).toEqual([MOCK_TERMS_PAGES.terms, MOCK_TERMS_PAGES.policy]);
    backend.destroy();
  });
});
