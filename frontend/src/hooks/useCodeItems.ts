import { useMemo } from 'react';
import { useQuery } from '@tanstack/react-query';
import { getCodeItems } from '@/api/codeSetup';
import { FALLBACK_CODE_ITEMS_BY_GROUP } from '@/lib/codeFallbacks';
import type { CodeItem } from '@/types';

export function localizeCodeLabel(
  item: Pick<CodeItem, 'label' | 'labels_i18n'>,
  language: string,
): string {
  const exact = item.labels_i18n?.[language];
  if (typeof exact === 'string' && exact.trim().length > 0) {
    return exact;
  }
  const baseLang = language.split('-')[0];
  const base = baseLang ? item.labels_i18n?.[baseLang] : undefined;
  if (typeof base === 'string' && base.trim().length > 0) {
    return base;
  }
  return item.label;
}

export function itemsByGroup(items: CodeItem[], groupCode: string): CodeItem[] {
  const filtered = items
    .filter((item) => item.group_code === groupCode && item.is_active)
    .sort((a, b) => a.sort_order - b.sort_order || a.label.localeCompare(b.label));
  if (filtered.length > 0) {
    return filtered;
  }
  return FALLBACK_CODE_ITEMS_BY_GROUP[groupCode] ?? [];
}

export function useCodeItems(groups: string[]) {
  const groupsKey = [...new Set(groups.map((g) => g.trim().toUpperCase()).filter(Boolean))]
    .sort()
    .join(',');
  const sortedGroups = useMemo(
    () => (groupsKey ? groupsKey.split(',') : []),
    [groupsKey],
  );

  const query = useQuery({
    queryKey: ['code-items', ...sortedGroups],
    queryFn: () => getCodeItems({ groups: sortedGroups }),
    staleTime: 5 * 60_000,
    enabled: sortedGroups.length > 0,
  });

  const allItems = useMemo(() => query.data ?? [], [query.data]);

  const getGroup = useMemo(
    () => (groupCode: string) => itemsByGroup(allItems, groupCode),
    [allItems],
  );

  return {
    ...query,
    items: allItems,
    getGroup,
  };
}
