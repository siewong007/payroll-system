import { useAppearance } from '@/context/ThemeContext';

type BrandLogoVariant = 'icon-dark' | 'icon-primary' | 'icon-auto' | 'lockup-dark' | 'lockup-light' | 'lockup-auto';

interface BrandLogoProps {
  variant?: BrandLogoVariant;
  alt?: string;
  className?: string;
  priority?: boolean;
}

type ConcreteBrandLogoVariant = Exclude<BrandLogoVariant, 'lockup-auto' | 'icon-auto'>;

const BRAND_ASSETS: Record<ConcreteBrandLogoVariant, { src: string; width: number; height: number }> = {
  'icon-dark': { src: '/branding/payrollmy-icon-dark.svg', width: 72, height: 72 },
  'icon-primary': { src: '/branding/payrollmy-icon-primary.svg', width: 72, height: 72 },
  'lockup-dark': { src: '/branding/payrollmy-lockup-dark.svg', width: 244, height: 72 },
  'lockup-light': { src: '/branding/payrollmy-lockup-light.svg', width: 244, height: 72 },
};

export function BrandLogo({
  variant = 'lockup-dark',
  alt = 'PayrollMY',
  className,
  priority = false,
}: BrandLogoProps) {
  const { resolvedTheme } = useAppearance();
  const isDark = resolvedTheme === 'dark';

  const resolvedVariant: ConcreteBrandLogoVariant =
    variant === 'lockup-auto'
      ? (isDark ? 'lockup-dark' : 'lockup-light')
      : variant === 'icon-auto'
        ? (isDark ? 'icon-dark' : 'icon-primary')
        : variant;

  const asset = BRAND_ASSETS[resolvedVariant];
  return (
    <img
      src={asset.src}
      alt={alt}
      width={asset.width}
      height={asset.height}
      decoding="async"
      fetchPriority={priority ? 'high' : undefined}
      className={className}
      draggable={false}
    />
  );
}
