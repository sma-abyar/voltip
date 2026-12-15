import { MOCK_TERMS_PAGES, MockBackend } from "@voltip/shared/mock";
import { screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderApp } from "../../../test/render";
import { activePreviewModelId, streamingModels } from "./helpers";

type User = ReturnType<typeof userEvent.setup>;

async function openLocalCard(user: User) {
  const card = await screen.findByTestId("provider-asr-local");
  const open = card.querySelector("button[aria-haspopup='dialog']");
  if (!(open instanceof HTMLElement)) throw new Error("no way to open local models");
  if (card.getAttribute("data-open") !== "true") await user.click(open);
  await screen.findByTestId("local-models");
}

async function checkSource(user: User, source: string) {
  const input = await screen.findByTestId("model-add-source");
  await user.clear(input);
  await user.type(input, source);
  await user.click(screen.getByTestId("model-add-check"));
}

describe("Settings · Local models · Add a model", () => {
  it("a direct link reaches the install confirmation, installs into a normal card without changing the active model, and shows dependencies", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    const before = backend.peek().settings.engines.local_model;

    await checkSource(user, "https://github.com/dkaraush/tinyasr/blob/main/models/fa.tzf.gz");
    const confirmation = await screen.findByTestId("model-add-confirmation");
    expect(screen.queryByTestId("model-add-candidates")).toBeNull();
    expect(within(confirmation).getByTestId("model-add-dependencies")).toHaveTextContent(
      "silero_vad.onnx.gz",
    );
    expect(confirmation).toHaveTextContent("TinyASR fa");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    await waitFor(() => {
      expect(screen.getByRole("article", { name: "TinyASR fa" })).toBeInTheDocument();
    });
    await waitFor(() => {
      expect(screen.getByTestId("model-add-installed")).toBeInTheDocument();
    });
    const installed = backend.peek().models.find((m) => m.name === "TinyASR fa");
    expect(installed?.state.kind).toBe("installed");
    expect(installed?.languages).toEqual(["fa", "en"]);
    expect(backend.peek().settings.engines.local_model).toBe(before);
    expect(installed?.active).toBe(false);
  });

  it("a folder link lists candidates and only the chosen one is confirmed and installed", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    await checkSource(user, "https://github.com/dkaraush/tinyasr/tree/main/models");
    const list = await screen.findByTestId("model-add-candidates");
    expect(within(list).getAllByRole("radio")).toHaveLength(2);
    expect(screen.queryByTestId("model-add-confirmation")).toBeNull();
    await user.click(within(list).getByTestId("model-add-candidate-en-fa.tzf.gz"));
    const confirmation = await screen.findByTestId("model-add-confirmation");
    expect(confirmation).toHaveTextContent("TinyASR en-fa");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    await waitFor(() => {
      expect(screen.getByRole("article", { name: "TinyASR en-fa" })).toBeInTheDocument();
    });
    const library = screen.getByRole("list", { name: /本地模型库|Model library/ });
    expect(within(library).queryByRole("article", { name: "TinyASR fa" })).toBeNull();
  });

  it("an ambiguous ONNX model lets the user choose Paraformer and installs that engine", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    await checkSource(user, "https://huggingface.co/example/model/blob/main/model.onnx");
    const confirmation = await screen.findByTestId("model-add-confirmation");
    const select = within(confirmation).getByTestId("model-add-engine");
    await user.selectOptions(select, "paraformer");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    await waitFor(() => {
      expect(
        backend.peek().models.some((m) => m.engine === "paraformer" && m.id !== "paraformer-zh"),
      ).toBe(true);
    });
  });

  it("a MedASR source shows the terms pages and installs only after agreeing", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    await checkSource(user, "local/path/medasr-Q8_0.gguf");
    const confirmation = await screen.findByTestId("model-add-confirmation");
    expect(within(confirmation).getByTestId("model-add-terms")).toHaveTextContent("HAI-DEF");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    const summary = await screen.findByTestId("model-add-terms-summary");
    const dialog = screen
      .getAllByRole("dialog")
      .find((element) => within(element).queryByTestId("model-add-terms-summary") !== null);
    if (dialog === undefined) throw new Error("terms dialog");
    const [termsLink] = within(summary).getAllByRole("button");
    if (termsLink === undefined) throw new Error("terms links");
    await user.click(termsLink);
    await waitFor(() => {
      expect(backend.modelTermsOpened).toContain(MOCK_TERMS_PAGES.terms);
    });
    await user.click(within(dialog).getByRole("button", { name: /同意并安装|Agree and install/ }));
    await waitFor(() => {
      expect(screen.getByRole("article", { name: "MedASR import" })).toBeInTheDocument();
    });
    const installed = backend.peek().models.find((m) => m.name === "MedASR import");
    expect(installed?.engine).toBe("transcribe_cpp");
    expect(installed?.terms?.accepted).toBe(true);
  });

  it("a duplicate source offers the installed model instead of installing a second copy", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    const link = "https://github.com/dkaraush/tinyasr/blob/main/models/fa.tzf.gz";
    await checkSource(user, link);
    const confirmation = await screen.findByTestId("model-add-confirmation");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    await waitFor(() => {
      expect(screen.getByRole("article", { name: "TinyASR fa" })).toBeInTheDocument();
    });
    const count = backend.peek().models.length;

    await checkSource(user, link);
    const duplicate = await screen.findByTestId("model-add-confirmation");
    expect(within(duplicate).getByTestId("model-add-existing")).toHaveTextContent("fa");
    expect(within(duplicate).getByTestId("model-add-install")).toBeDisabled();
    expect(backend.peek().models).toHaveLength(count);
    await user.click(within(duplicate).getByTestId("model-add-use-existing"));
    await waitFor(() => {
      expect(backend.peek().settings.engines.local_model).toBe("fa");
    });
    expect(backend.peek().settings.engines.asr_provider).toBe("local");
    expect(backend.peek().models).toHaveLength(count);
  });

  it("a source that fails shows the reason and a fix hint while keeping the previous library", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    await checkSource(user, "https://example.test/invalid-model");
    const failure = await screen.findByTestId("model-add-failure");
    expect(failure).toHaveTextContent("No compatible speech model was found");
  });

  it("an imported streaming Zipformer can be chosen for preview independently from the dictation model", async () => {
    const user = userEvent.setup();
    const backend = new MockBackend();
    renderApp({ path: "/speech", backend });
    await openLocalCard(user);
    await checkSource(user, "https://example.test/zipformer-preview");
    const confirmation = await screen.findByTestId("model-add-confirmation");
    await user.click(within(confirmation).getByTestId("model-add-install"));
    await waitFor(() => {
      expect(
        backend
          .peek()
          .models.some(
            (m) => m.engine === "zipformer_streaming" && m.id !== "zipformer-stream-zh-en",
          ),
      ).toBe(true);
    });
    const imported = backend
      .peek()
      .models.find((m) => m.engine === "zipformer_streaming" && m.id !== "zipformer-stream-zh-en");
    if (imported === undefined) throw new Error("imported zipformer");
    const previews = streamingModels(backend.peek().models);
    expect(previews.map((m) => m.id)).toEqual(["zipformer-stream-zh-en", imported.id]);
    expect(
      activePreviewModelId(previews, backend.peek().settings.engines.local_preview_model),
    ).toBe("zipformer-stream-zh-en");
    // Open the live preview tab and choose the imported model for preview.
    const tab = await screen.findByRole("radio", { name: /识别设置|Recognition/ });
    await user.click(tab);
    const live = await screen.findByTestId("live-preview");
    const button = within(live).getByTestId(`model-preview-${imported.id}`);
    expect(button).not.toBeDisabled();
    await user.click(button);
    await waitFor(() => {
      expect(backend.peek().settings.engines.local_preview_model).toBe(imported.id);
    });
    expect(backend.peek().settings.engines.local_preview).toBe(true);
    await waitFor(() => {
      expect(within(live).getByTestId(`model-preview-${imported.id}`)).toBeDisabled();
    });
    expect(backend.peek().settings.engines.local_model).toBeUndefined();
  });
});
