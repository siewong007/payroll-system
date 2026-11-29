import { ChangePasswordCard } from '@/components/security/ChangePasswordCard';
import { TwoFactorSetup } from '@/components/security/TwoFactorSetup';
import { PasskeyManagement } from '@/components/security/PasskeyManagement';
import { LinkedAccounts } from '@/components/security/LinkedAccounts';

export function SecuritySection() {
  return (
    <div className="space-y-6">
      <ChangePasswordCard />
      <TwoFactorSetup />
      <PasskeyManagement />
      <LinkedAccounts />
    </div>
  );
}
