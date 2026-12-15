import {
  type ModelEngine,
  type ModelState,
  type SourceCandidate,
  isRecognitionModel,
} from "@voltip/shared";
import { Badge, Button, Input, Progress, cx, useBackend, useI18n, useUiState } from "@voltip/ui";
import { useState } from "react";
import { useShell } from "../../../app/shell-context";
import {
  activateLocalModel,
  downloadFraction,
  formatBytes,
  languageSummary,
  modelEngineLabel,
} from "./helpers";

/** Add a local model from a link (GitHub folder/file, raw link, Hugging Face) or a local path
 *  (§10.11): a compact source field, metadata-only preview, candidate choice for folders, a
 *  confirmation with sizes and dependencies, install progress with cancel, and the installed card
 *  in the normal library below without a restart. */
export function AddModel() {
  const { backend } = useBackend();
  const shell = useShell();
  const { t } = useI18n();
  const state = useUiState();
  const add = state.model_add;
  // Keep the field in step with a source the core accepted (the shell may have normalised it),
  // without an effect: an edit remembers the core source it was typed against.
  const [sourceField, setSourceField] = useState({ core: add.source, value: add.source });
  const source = sourceField.core === add.source ? sourceField.value : add.source;
  const [choice, setChoice] = useState<{
    signature: string;
    key: string;
    engine?: ModelEngine;
  } | null>(null);

  const preview = add.preview;
  const signature = preview === undefined ? "" : preview.candidates.map((c) => c.key).join("|");
  const selectedKey = choice?.signature === signature ? choice.key : null;
  const engine = choice?.signature === signature ? choice.engine : undefined;

  const single = preview?.candidates.length === 1 ? preview.candidates[0] : undefined;
  const candidate = preview?.candidates.find((c) => c.key === selectedKey) ?? single ?? undefined;
  const chosenEngine =
    candidate !== undefined && engine !== undefined && candidate.engine_options.includes(engine)
      ? engine
      : candidate?.engine;

  const previewing = add.status.kind === "previewing";
  const installing = add.status.kind === "installing";
  const busy = previewing || installing;
  const failed = add.status.kind === "failed" ? add.status.message : undefined;

  const check = () => {
    if (source.trim() === "" || busy) return;
    void backend.invoke("model_source_preview", { source });
  };
  const cancel = () => {
    void backend.invoke("model_source_cancel");
  };
  const install = (pick: SourceCandidate, acceptTerms: boolean) => {
    if (chosenEngine === undefined) return;
    void backend.invoke("model_source_install", {
      candidate: pick.key,
      ...(pick.engine_options.length > 1 ? { engine: chosenEngine } : {}),
      acceptTerms,
    });
  };
  const requestInstall = (pick: SourceCandidate) => {
    if (pick.terms !== undefined && !pick.terms.accepted) {
      shell.confirm({
        title: t("model.terms.title"),
        body: <SourceTermsSummary candidate={pick} />,
        confirmLabel: t("model.add.agreeInstall"),
        cancelLabel: t("model.terms.decline"),
        tone: "primary",
        onConfirm: () => {
          install(pick, true);
        },
      });
      return;
    }
    install(pick, false);
  };
  const existing = (id: string): ModelState | undefined => state.models.find((m) => m.id === id);
  const useExisting = (model: ModelState) => {
    if (isRecognitionModel(model)) {
      void backend.invoke("settings_set_engines", {
        engines: activateLocalModel(state.settings.engines, model.id),
      });
      shell.toast({ message: t("model.activated", { name: model.name }), duration: 3000 });
    } else {
      void backend.invoke("settings_set_engines", {
        engines: { ...state.settings.engines, local_preview_model: model.id, local_preview: true },
      });
      shell.toast({ message: t("model.add.previewSet", { name: model.name }), duration: 3000 });
    }
  };

  const progress = add.progress;
  const progressLabel =
    progress?.kind === "downloading"
      ? t("model.add.downloading", {
          percent: Math.round(downloadFraction(progress) * 100),
          file: progress.file,
        })
      : t("model.state.verifying");

  return (
    <div
      className="flex flex-col gap-2 rounded-6 border border-border px-3 py-2.5"
      data-testid="model-add">
      <div className="flex flex-col gap-0.5">
        <span className="text-[13px] font-medium text-fg">{t("model.add.title")}</span>
        <span className="text-[11px] leading-4 text-fg-subtle">{t("model.add.note")}</span>
      </div>
      <form
        className="flex flex-wrap items-center gap-2"
        onSubmit={(e) => {
          e.preventDefault();
          check();
        }}>
        <Input
          size="sm"
          icon="link"
          mono
          className="min-w-[220px] flex-1"
          aria-label={t("model.add.sourceLabel")}
          placeholder={t("model.add.placeholder")}
          value={source}
          disabled={installing}
          onChange={(e) => {
            setSourceField({ core: add.source, value: e.target.value });
          }}
          data-testid="model-add-source"
        />
        <Button
          size="sm"
          variant="outline"
          icon="search"
          type="submit"
          disabled={busy || source.trim() === ""}
          data-testid="model-add-check">
          {previewing ? t("model.add.checking") : t("model.add.check")}
        </Button>
        {busy && (
          <Button
            size="sm"
            variant="text"
            icon="stop"
            type="button"
            data-testid="model-add-cancel"
            onClick={cancel}>
            {t("model.action.cancel")}
          </Button>
        )}
      </form>
      {previewing && <Progress indeterminate size={6} label={t("model.add.checking")} />}
      {installing && (
        <div className="flex flex-col gap-1" data-testid="model-add-progress">
          {progress?.kind === "downloading" && progress.total > 0 ? (
            <Progress
              value={downloadFraction(progress)}
              segments={24}
              size={6}
              label={progressLabel}
            />
          ) : (
            <Progress indeterminate size={6} label={progressLabel} />
          )}
          <span className="mono text-[10px] text-fg-subtle">{progressLabel}</span>
        </div>
      )}
      {failed !== undefined && (
        <p
          className="rounded-6 bg-danger-soft px-3 py-2 text-[12px] break-words text-danger"
          role="alert"
          data-testid="model-add-failure">
          {failed}
        </p>
      )}
      {!installing && preview !== undefined && (
        <div className="flex flex-col gap-2" data-testid="model-add-preview">
          {preview.candidates.length > 1 && (
            <div
              className="flex flex-col gap-1"
              role="radiogroup"
              aria-label={t("model.add.selectTitle")}
              data-testid="model-add-candidates">
              <span className="text-[12px] text-fg-muted">{t("model.add.selectTitle")}</span>
              <div className="flex flex-wrap gap-1.5">
                {preview.candidates.map((c) => {
                  const selected = selectedKey === c.key;
                  const engineLabel = modelEngineLabel(c.engine, t);
                  return (
                    <button
                      key={c.key}
                      type="button"
                      role="radio"
                      aria-checked={selected}
                      data-testid={`model-add-candidate-${c.key}`}
                      className={cx(
                        "flex max-w-full flex-col items-start gap-0.5 rounded-6 border px-2.5 py-1.5 text-left text-[12px] transition-colors",
                        selected
                          ? "border-fg bg-inset text-fg"
                          : "border-border text-fg-muted hover:border-fg-subtle hover:text-fg",
                      )}
                      onClick={() => {
                        setChoice({ signature, key: c.key });
                      }}>
                      <span className="flex flex-wrap items-center gap-1.5">
                        <span className="font-medium">{c.name}</span>
                        <Badge mono>{engineLabel}</Badge>
                        <Badge mono>{formatBytes(c.total_bytes)}</Badge>
                        {c.existing_id !== undefined && (
                          <Badge tone="ok">{t("model.state.installed")}</Badge>
                        )}
                      </span>
                      <span className="max-w-[28rem] text-[11px] break-words text-fg-subtle">
                        {c.description}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>
          )}
          {candidate !== undefined && (
            <CandidateConfirmation
              candidate={candidate}
              chosenEngine={chosenEngine}
              onEngine={(next) => {
                setChoice({ signature, key: candidate.key, engine: next });
              }}
              existing={
                candidate.existing_id === undefined ? undefined : existing(candidate.existing_id)
              }
              onInstall={() => {
                requestInstall(candidate);
              }}
              onUseExisting={useExisting}
              installedId={add.status.kind === "installed" ? add.status.id : undefined}
              busy={busy}
            />
          )}
        </div>
      )}
      {!installing && add.status.kind === "installed" && preview === undefined && (
        <p className="text-[12px] text-ok" data-testid="model-add-installed">
          {t("model.add.installed", { name: add.status.id })}
        </p>
      )}
      {!busy && failed !== undefined && preview === undefined && (
        <span className="text-[11px] text-fg-subtle">{t("model.add.fixHint")}</span>
      )}
    </div>
  );
}

function CandidateConfirmation({
  candidate,
  chosenEngine,
  onEngine,
  existing,
  onInstall,
  onUseExisting,
  installedId,
  busy,
}: {
  candidate: SourceCandidate;
  chosenEngine: ModelEngine | undefined;
  onEngine: (engine: ModelEngine) => void;
  existing: ModelState | undefined;
  onInstall: () => void;
  onUseExisting: (model: ModelState) => void;
  installedId: string | undefined;
  busy: boolean;
}) {
  const { t } = useI18n();
  const languages = languageSummary(candidate.languages, t);
  const engineLabel = modelEngineLabel(chosenEngine ?? candidate.engine, t);
  const done = installedId !== undefined;
  return (
    <div
      className="flex flex-col gap-2 rounded-6 bg-inset p-3 text-[12px] leading-5"
      data-testid="model-add-confirmation">
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="text-[13px] font-medium text-fg">{candidate.name}</span>
        {candidate.engine_options.length > 1 && (
          <label className="flex items-center gap-1.5 text-fg-muted">
            <span>{t("model.add.family")}</span>
            <select
              className="rounded-4 border border-field-edge bg-field px-1.5 py-0.5 text-[12px] text-fg"
              value={chosenEngine ?? candidate.engine}
              disabled={busy}
              data-testid="model-add-engine"
              onChange={(e) => {
                const next = candidate.engine_options.find((option) => option === e.target.value);
                if (next !== undefined) onEngine(next);
              }}>
              {candidate.engine_options.map((engine) => (
                <option key={engine} value={engine}>
                  {modelEngineLabel(engine, t)}
                </option>
              ))}
            </select>
          </label>
        )}
        {candidate.engine_options.length <= 1 && <Badge mono>{engineLabel}</Badge>}
        <Badge mono>{formatBytes(candidate.total_bytes)}</Badge>
        {languages.text !== undefined && (
          <Badge mono title={languages.title}>
            {languages.text}
          </Badge>
        )}
      </div>
      <p className="text-fg-muted">{candidate.description}</p>
      {candidate.existing_id !== undefined && (
        <div
          className="flex flex-wrap items-center gap-2 rounded-6 bg-ok-soft px-2.5 py-1.5 text-ok"
          data-testid="model-add-existing">
          <span>{t("model.add.alreadyInstalled", { id: candidate.existing_id })}</span>
          {existing !== undefined && (
            <Button
              size="sm"
              variant="primary"
              icon="check"
              data-testid="model-add-use-existing"
              onClick={() => {
                onUseExisting(existing);
              }}>
              {t("model.add.useExisting")}
            </Button>
          )}
        </div>
      )}
      <div className="flex flex-col gap-1">
        <span className="text-fg-subtle">{t("model.add.files")}</span>
        <ul className="flex flex-col gap-0.5">
          {candidate.files.map((file) => (
            <li key={file.name} className="mono flex flex-wrap gap-x-2 text-[11px] text-fg-muted">
              <span className="text-fg">{file.name}</span>
              <span>{formatBytes(file.size_bytes)}</span>
              <span className="truncate text-fg-subtle" title={file.source}>
                {file.source}
              </span>
            </li>
          ))}
        </ul>
      </div>
      {candidate.dependencies.length > 0 && (
        <div className="flex flex-col gap-1" data-testid="model-add-dependencies">
          <span className="text-fg-subtle">{t("model.add.dependencies")}</span>
          <ul className="flex flex-col gap-0.5">
            {candidate.dependencies.map((dep) => (
              <li key={dep.name} className="flex flex-col gap-0.5 text-[11px] text-fg-muted">
                <span className="mono flex flex-wrap gap-x-2">
                  <span className="text-fg">{dep.name}</span>
                  <span>{formatBytes(dep.size_bytes)}</span>
                </span>
                <span className="text-fg-subtle">
                  {dep.source} · {dep.note}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
      {candidate.terms !== undefined && (
        <div
          className="flex flex-wrap items-center gap-x-2 gap-y-1 text-fg-muted"
          data-testid="model-add-terms">
          <span>
            {t(candidate.terms.accepted ? "model.terms.noticeAccepted" : "model.terms.notice")}
          </span>
          <SourceTermsLinks candidate={candidate} />
        </div>
      )}
      <div className="flex flex-wrap items-center gap-2">
        {done ? (
          <span className="text-ok" role="status" data-testid="model-add-installed">
            {t("model.add.installed", { name: installedId })}
          </span>
        ) : (
          <Button
            size="sm"
            variant="primary"
            icon="download"
            disabled={busy || candidate.existing_id !== undefined}
            data-testid="model-add-install"
            onClick={onInstall}>
            {t("model.add.install")}
          </Button>
        )}
      </div>
    </div>
  );
}

function SourceTermsLinks({ candidate }: { candidate: SourceCandidate }) {
  const { backend } = useBackend();
  const { t } = useI18n();
  const terms = candidate.terms;
  if (terms === undefined) return null;
  return (
    <span className="flex flex-wrap gap-x-2">
      {(["terms", "policy"] as const).map((link) => (
        <button
          key={link}
          type="button"
          className="text-accent underline-offset-2 hover:underline"
          onClick={() => {
            void backend.modelTermsSourceOpen(terms.kind, link);
          }}>
          {t(link === "terms" ? "model.terms.terms" : "model.terms.policy")}
        </button>
      ))}
    </span>
  );
}

/** What the terms say, before installing an imported model under them (MedASR). */
function SourceTermsSummary({ candidate }: { candidate: SourceCandidate }) {
  const { t } = useI18n();
  return (
    <div
      className="flex flex-col gap-2 text-[13px] leading-5"
      data-testid="model-add-terms-summary">
      <p>{t("model.terms.lede")}</p>
      <ul className="flex list-disc flex-col gap-1 pl-5">
        <li>{t("model.terms.pointUse")}</li>
        <li>{t("model.terms.pointOutput")}</li>
        <li>{t("model.terms.pointShare")}</li>
      </ul>
      <SourceTermsLinks candidate={candidate} />
      <p className="text-[12px] text-fg-subtle">{t("model.terms.recorded")}</p>
    </div>
  );
}
