import { useEffect, useRef } from 'react';
import { on } from '../lib/events';
import { formatBytes } from '../lib/format';
import { idioma, t } from '../lib/i18n';
import { recuperable } from '../lib/limpieza';

export default function NotificationManager() {
  const permissionRef = useRef<NotificationPermission>('default');

  useEffect(() => {
    if ('Notification' in window) {
      permissionRef.current = Notification.permission;
    }

    const offs = [
      on('analysis:started', () => {
        // Request permission when analysis starts (needs user gesture context,
        // but this is close enough — triggered by button click)
        if ('Notification' in window && permissionRef.current === 'default') {
          Notification.requestPermission().then(p => {
            permissionRef.current = p;
          });
        }
      }),
      on('analysis:completed', (data: any) => {
        if ('Notification' in window && permissionRef.current === 'granted') {
          const summary = data.results?.[0]?.report?.summary;
          const recoverable = recuperable(data);
          const files = summary?.files_scanned;

          new Notification(t('aviso.completo'), {
            body: recoverable
              ? t('aviso.encontrado', { cifra: formatBytes(recoverable), n: files?.toLocaleString(idioma()) || '?' })
              : t('aviso.terminado'),
            icon: '/favicon.svg',
          });
        }
      }),
    ];
    return () => offs.forEach(off => off());
  }, []);

  return null; // headless component
}
