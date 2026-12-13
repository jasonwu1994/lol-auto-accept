import React, {useEffect, useMemo, useState} from 'react';
import {useTranslation} from 'react-i18next';
import {ProgressBar} from '@heroui/react';
import {Button, Switch} from '../common/Controls';
import withErrorBoundary from '../error/withErrorBoundary';
import {augmentApi} from '../../features/augment-ocr/api';
import {HelpBadge} from '../../features/augment-ocr/HelpBadge';

function AugmentAssistCard() {
  const {t} = useTranslation();
  const [status, setStatus] = useState(null);
  const [heroes, setHeroes] = useState([]);
  const [downloadProgress, setDownloadProgress] = useState(null);
  const [enableBusy, setEnableBusy] = useState(false);
  const [guideBusy, setGuideBusy] = useState(false);
  const [error, setError] = useState(null);

  useEffect(() => {
    let disposed = false;
    let unlistenStatus = () => {};
    let unlistenDl = () => {};

    augmentApi
      .getStatus()
      .then(st => {
        if (!disposed) setStatus(st);
      })
      .catch(() => {});

    augmentApi
      .listHeroes()
      .then(list => {
        if (!disposed) setHeroes(list);
      })
      .catch(() => {});

    augmentApi
      .listenStatus(next => {
        if (!disposed) {
          setStatus(next);
          if (next?.modelReady) setDownloadProgress(null);
        }
      })
      .then(stop => (disposed ? stop() : (unlistenStatus = stop)))
      .catch(() => {});

    augmentApi
      .listenModelProgress(prog => {
        if (!disposed) setDownloadProgress(prog);
      })
      .then(stop => (disposed ? stop() : (unlistenDl = stop)))
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenStatus();
      unlistenDl();
    };
  }, []);

  const detectedHeroName = useMemo(() => {
    const key = status?.detectedChampion?.trim().toLowerCase();
    if (!key) return null;
    const found = heroes.find(
      h =>
        String(h.id) === key ||
        h.slug.toLowerCase() === key ||
        h.riotId.toLowerCase() === key ||
        h.zhTwName.toLowerCase() === key ||
        h.cnName.toLowerCase() === key,
    );
    return found?.zhTwName || status?.detectedChampion || null;
  }, [heroes, status?.detectedChampion]);

  const handleToggleEnabled = async checked => {
    if (enableBusy) return;
    setEnableBusy(true);
    setError(null);
    setStatus(prev => (prev ? {...prev, enabled: checked} : prev));
    try {
      const next = await augmentApi.setEnabled(checked);
      setStatus(next);
      setDownloadProgress(null);
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    } finally {
      setEnableBusy(false);
    }
  };

  const handleToggleGuide = async () => {
    if (guideBusy) return;
    setGuideBusy(true);
    setError(null);
    const nextVisible = !(status?.guideVisible ?? false);
    try {
      const next = await augmentApi.setGuideWindow(nextVisible, false);
      setStatus(next);
    } catch (err) {
      setError(err?.message ?? String(err));
    } finally {
      setGuideBusy(false);
    }
  };

  const handleToggleClickThrough = async checked => {
    setError(null);
    setStatus(prev => (prev ? {...prev, clickThrough: checked} : prev));
    try {
      const next = await augmentApi.setClickThrough(checked);
      setStatus(next);
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    }
  };

  const handleToggleCaptureVisible = async checked => {
    setError(null);
    setStatus(prev => (prev ? {...prev, excludeFromCapture: !checked} : prev));
    try {
      const next = await augmentApi.setExcludeFromCapture(!checked);
      setStatus(next);
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    }
  };

  const handleToggleChampSelectGuide = async checked => {
    setError(null);
    setStatus(prev => (prev ? {...prev, showGuideInChampSelect: checked} : prev));
    try {
      const next = await augmentApi.setShowGuideInChampSelect(checked);
      setStatus(next);
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    }
  };

  const handleToggleAutoItemSets = async checked => {
    setError(null);
    setStatus(prev => (prev ? {...prev, autoItemSets: checked} : prev));
    try {
      const next = await augmentApi.setAutoItemSets(checked);
      setStatus(next);
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    }
  };

  const enabled = Boolean(status?.enabled);
  const clickThrough = status?.clickThrough ?? true;
  const captureVisible = !(status?.excludeFromCapture ?? false);
  const showGuideInChampSelect = status?.showGuideInChampSelect ?? true;
  const autoItemSets = status?.autoItemSets ?? true;
  const apiIncompatible = Boolean(status?.apiIncompatible);

  const downloadPercent =
    downloadProgress && downloadProgress.total > 0
      ? Math.min(100, Math.round((downloadProgress.downloaded / downloadProgress.total) * 100))
      : 0;

  let statusText = t('main.augmentAssist.statusDisabled');
  let statusKind = 'idle';
  if (downloadProgress) {
    statusText =
      downloadProgress.total > 0
        ? t('main.augmentAssist.statusDownloadingPercent', {percent: downloadPercent})
        : t('main.augmentAssist.statusDownloading');
    statusKind = 'working';
  } else if (apiIncompatible) {
    statusText = t('main.augmentAssist.statusIncompatible');
    statusKind = 'error';
  } else if (enabled) {
    statusKind = 'active';
    if (status?.liveInGame) {
      statusText = detectedHeroName
        ? t('main.augmentAssist.statusInGameHero', {hero: detectedHeroName})
        : t('main.augmentAssist.statusInGame');
    } else if (status?.inChampSelect) {
      statusText = detectedHeroName
        ? t('main.augmentAssist.statusChampSelectHero', {hero: detectedHeroName})
        : t('main.augmentAssist.statusChampSelect');
    } else {
      statusText = t('main.augmentAssist.statusStandby');
    }
  }

  return (
    <section
      className="panel panel-stack augment-home-panel"
      aria-labelledby="augment-assist-title"
    >
      <div className="augment-home-head">
        <div className="augment-home-title-group">
          <h2 id="augment-assist-title" className="panel-title">
            {t('main.augmentAssist.title')}
          </h2>
          <span className={`augment-home-status is-${statusKind}`}>
            <span className="augment-home-dot" aria-hidden="true"/>
            {statusText}
          </span>
        </div>
        <div className="augment-home-master">
          <label htmlFor="augment-assist-enable-btn" className="augment-home-master-label">
            {t('main.augmentAssist.enable')}
          </label>
          <Switch
            id="augment-assist-enable-btn"
            aria-label={t('main.augmentAssist.enable')}
            checked={enabled}
            disabled={enableBusy}
            onChange={handleToggleEnabled}
          />
        </div>
      </div>

      <span className="setting-field">{t('main.augmentAssist.description')}</span>

      {downloadProgress && (
        <div className="augment-home-progress">
          <ProgressBar
            aria-label={t('main.augmentAssist.statusDownloading')}
            value={downloadPercent}
            isIndeterminate={!downloadProgress.total}
            size="sm"
          >
            <ProgressBar.Track>
              <ProgressBar.Fill/>
            </ProgressBar.Track>
          </ProgressBar>
          <span className="augment-home-progress-text">
            {downloadProgress.file} · {(downloadProgress.downloaded / 1024 / 1024).toFixed(1)} MB
            {downloadProgress.total > 0
              ? ` / ${(downloadProgress.total / 1024 / 1024).toFixed(1)} MB`
              : ''}
          </span>
        </div>
      )}

      {(error || status?.lastError) && (
        <div className="augment-home-error" role="alert">
          {error || status?.lastError}
        </div>
      )}

      <div className="panel-divider"/>

      <div className="augment-home-footer">
        <div className="augment-home-actions">
          <Button
            type={status?.guideVisible ? undefined : 'primary'}
            disabled={guideBusy}
            onClick={handleToggleGuide}
          >
            {status?.guideVisible
              ? t('main.augmentAssist.closeGuide')
              : t('main.augmentAssist.openGuide')}
          </Button>
        </div>

        <div className="augment-home-prefs">
          <div className="augment-home-pref">
            <label htmlFor="augment-champ-select-guide-btn">
              {t('main.augmentAssist.showGuideInChampSelect')}
            </label>
            <HelpBadge
              label={t('main.augmentAssist.showGuideInChampSelectHelpLabel')}
              title={t('main.augmentAssist.showGuideInChampSelect')}
              lines={[
                t('main.augmentAssist.showGuideInChampSelectHelp1'),
                t('main.augmentAssist.showGuideInChampSelectHelp2'),
                t('main.augmentAssist.showGuideInChampSelectHelp3'),
              ]}
            />
            <Switch
              id="augment-champ-select-guide-btn"
              size="small"
              aria-label={t('main.augmentAssist.showGuideInChampSelect')}
              checked={showGuideInChampSelect}
              onChange={handleToggleChampSelectGuide}
            />
          </div>

          <div className="augment-home-pref">
            <label htmlFor="augment-auto-item-sets-btn">
              {t('main.augmentAssist.autoItemSets')}
            </label>
            <HelpBadge
              label={t('main.augmentAssist.autoItemSetsHelpLabel')}
              title={t('main.augmentAssist.autoItemSets')}
              lines={[t('main.augmentAssist.autoItemSetsHelp1')]}
            />
            <Switch
              id="augment-auto-item-sets-btn"
              size="small"
              aria-label={t('main.augmentAssist.autoItemSets')}
              checked={autoItemSets}
              onChange={handleToggleAutoItemSets}
            />
          </div>

          <div className="augment-home-pref">
            <label htmlFor="augment-click-through-btn">
              {t('main.augmentAssist.clickThrough')}
            </label>
            <HelpBadge
              label={t('main.augmentAssist.clickThroughHelpLabel')}
              title={t('main.augmentAssist.clickThrough')}
              lines={[
                t('main.augmentAssist.clickThroughHelp1'),
                t('main.augmentAssist.clickThroughHelp2'),
                t('main.augmentAssist.clickThroughHelp3'),
              ]}
            />
            <Switch
              id="augment-click-through-btn"
              size="small"
              aria-label={t('main.augmentAssist.clickThrough')}
              checked={clickThrough}
              onChange={handleToggleClickThrough}
            />
          </div>

          <div className="augment-home-pref">
            <label htmlFor="augment-capture-visible-btn">
              {t('main.augmentAssist.captureVisible')}
            </label>
            <HelpBadge
              label={t('main.augmentAssist.captureVisibleHelpLabel')}
              title={t('main.augmentAssist.captureVisible')}
              align="right"
              lines={[
                t('main.augmentAssist.captureVisibleHelp1'),
                t('main.augmentAssist.captureVisibleHelp2'),
                t('main.augmentAssist.captureVisibleHelp3'),
              ]}
            />
            <Switch
              id="augment-capture-visible-btn"
              size="small"
              aria-label={t('main.augmentAssist.captureVisible')}
              checked={captureVisible}
              onChange={handleToggleCaptureVisible}
            />
          </div>
        </div>
      </div>
    </section>
  );
}

export default withErrorBoundary(AugmentAssistCard);
