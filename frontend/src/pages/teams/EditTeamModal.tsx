import { useId } from 'react';
import { useTranslation } from 'react-i18next';
import { Loader2 } from 'lucide-react';
import { FormField } from '@/components/ui/FormField';
import { Modal } from '@/components/ui/Modal';
import { useCodeItems } from '@/hooks/useCodeItems';
import { getTagStyle } from './teamStyles';

export function EditTeamModal({
  open,
  editFormId,
  teamName,
  setTeamName,
  teamDescription,
  setTeamDescription,
  teamTag,
  setTeamTag,
  teamIsActive,
  setTeamIsActive,
  existingTags,
  isSaving,
  error,
  onSubmit,
  onClose,
}: {
  open: boolean;
  editFormId: string;
  teamName: string;
  setTeamName: (v: string) => void;
  teamDescription: string;
  setTeamDescription: (v: string) => void;
  teamTag: string;
  setTeamTag: (v: string) => void;
  teamIsActive: boolean;
  setTeamIsActive: (v: boolean) => void;
  existingTags: string[];
  isSaving: boolean;
  error: string;
  onSubmit: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const tagListId = useId();
  const { getGroup } = useCodeItems(['TEAM_TAG']);
  const mergedTags = Array.from(
    new Set([
      ...existingTags,
      ...getGroup('TEAM_TAG').map((item) => item.code),
    ]),
  );
  return (
      <Modal
        open={open}
        onClose={() => {
          if (!isSaving) {
            onClose();
          }
        }}
        title={t('teams.editTitle')}
        footer={
          <div className="flex flex-col-reverse sm:flex-row justify-end gap-3">
            <button
              type="button"
              onClick={onClose}
              disabled={isSaving}
              className="btn-secondary"
            >
              {t('common.cancel')}
            </button>
            <button type="submit" form={editFormId} disabled={!teamName.trim() || isSaving} className="btn-primary">
              {isSaving && <Loader2 className="w-4 h-4 animate-spin" aria-hidden="true" />}
              {isSaving ? t('common.saving') : t('common.saveChanges')}
            </button>
          </div>
        }
      >
        <form
          id={editFormId}
          onSubmit={(e) => {
            e.preventDefault();
            onSubmit();
          }}
          className="space-y-4"
        >
          <FormField label={t('teams.teamName')} required>
            {(aria) => (
              <input
                {...aria}
                type="text"
                value={teamName}
                onChange={(e) => setTeamName(e.target.value)}
                className="form-input"
                required
              />
            )}
          </FormField>
          <FormField label={t('common.description')}>
            {(aria) => (
              <textarea
                {...aria}
                value={teamDescription}
                onChange={(e) => setTeamDescription(e.target.value)}
                className="form-input"
                rows={3}
              />
            )}
          </FormField>
          <div>
            <FormField label={t('teams.tag')}>
              {(aria) => (
                <>
                  <input
                    {...aria}
                    type="text"
                    list={tagListId}
                    value={teamTag}
                    onChange={(e) => setTeamTag(e.target.value)}
                    className="form-input"
                    placeholder={t('teams.tagPlaceholder')}
                  />
                  <datalist id={tagListId}>
                    {mergedTags.map((tag) => (
                      <option key={tag} value={tag} />
                    ))}
                  </datalist>
                </>
              )}
            </FormField>
            {mergedTags.length > 0 && (
              <div className="flex gap-1.5 mt-2 overflow-x-auto pb-1 sm:flex-wrap sm:overflow-visible sm:pb-0 scrollbar-thin">
                {mergedTags.map((tag) => {
                  const style = getTagStyle(tag);
                  return (
                    <button
                      key={tag}
                      type="button"
                      aria-pressed={teamTag === tag}
                      onClick={() => setTeamTag(tag)}
                      className={`shrink-0 min-h-11 sm:min-h-0 text-xs px-3 py-1.5 sm:py-1 rounded-full font-medium transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-[var(--ring)] ${
                        teamTag === tag ? `${style.bg} ${style.text} ring-2 ring-offset-1 dark:ring-offset-slate-900 ring-gray-400 dark:ring-slate-500` : `${style.bg} ${style.text} opacity-75 hover:opacity-100`
                      }`}
                    >
                      {tag}
                    </button>
                  );
                })}
              </div>
            )}
          </div>
          <label className="min-h-11 sm:min-h-0 flex items-center gap-2.5 cursor-pointer">
            <input
              type="checkbox"
              checked={teamIsActive}
              onChange={(e) => setTeamIsActive(e.target.checked)}
              className="w-4 h-4 rounded border-gray-300 dark:border-slate-700 accent-[var(--accent-1)]"
            />
            <span className="text-sm text-gray-700 dark:text-slate-200">{t('common.active')}</span>
          </label>
          {error && (
            <p role="alert" className="text-sm text-red-600 dark:text-red-400">
              {error}
            </p>
          )}
        </form>
      </Modal>
  );
}
