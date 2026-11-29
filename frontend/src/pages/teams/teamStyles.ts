export const TAG_COLORS: Record<string, { bg: string; text: string; icon: string }> = {
  engineering: {
    bg: 'bg-blue-100 dark:bg-blue-500/15',
    text: 'text-blue-700 dark:text-blue-300',
    icon: 'bg-blue-600 dark:bg-blue-500',
  },
  sales: {
    bg: 'bg-green-100 dark:bg-emerald-500/15',
    text: 'text-green-700 dark:text-emerald-300',
    icon: 'bg-green-600 dark:bg-emerald-500',
  },
  marketing: {
    bg: 'bg-zinc-100 dark:bg-zinc-800',
    text: 'text-zinc-700 dark:text-zinc-300',
    icon: 'bg-zinc-600 dark:bg-zinc-500',
  },
  support: {
    bg: 'bg-orange-100 dark:bg-orange-500/15',
    text: 'text-orange-700 dark:text-orange-300',
    icon: 'bg-orange-600 dark:bg-orange-500',
  },
  corporate: {
    bg: 'bg-slate-100 dark:bg-slate-700/60',
    text: 'text-slate-700 dark:text-slate-200',
    icon: 'bg-slate-600 dark:bg-slate-500',
  },
  project: {
    bg: 'bg-pink-100 dark:bg-pink-500/15',
    text: 'text-pink-700 dark:text-pink-300',
    icon: 'bg-pink-600 dark:bg-pink-500',
  },
  general: {
    bg: 'bg-gray-100 dark:bg-slate-800',
    text: 'text-gray-700 dark:text-slate-300',
    icon: 'bg-gray-500 dark:bg-slate-600',
  },
};

export function getTagStyle(tag: string) {
  return TAG_COLORS[tag.toLowerCase()] || TAG_COLORS.general;
}

