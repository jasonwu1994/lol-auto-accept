import React, {useEffect, useState} from 'react';
import {useDispatch, useSelector} from 'react-redux';
import {useTranslation} from 'react-i18next';
import {HolderOutlined} from '@ant-design/icons';
import {Button, Switch} from '../common/Controls';
import withErrorBoundary from '../error/withErrorBoundary';
import useDragSort from '../common/useDragSort';
import {augmentApi} from '../../features/augment-ocr/api';
import {HelpBadge} from '../../features/augment-ocr/HelpBadge';
import {movePanel, normalizeOverlayConfig, panelMeta, setPanelEnabled} from '../../features/overlay/panels';
import '../../features/overlay/overlay-settings.css';

/** Main-window settings of the floating in-game window: on/off, which panels and their order. */
function OverlaySettingsCard() {
  const {t} = useTranslation();
  const dispatch = useDispatch();
  const saved = normalizeOverlayConfig(useSelector(state => state.ConfigReducer.overlay));
  // The dropped order shows at once; the config only changes once the backend saved it.
  const [pending, setPending] = useState(null);
  const config = pending ?? saved;
  const [status, setStatus] = useState(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState(null);

  useEffect(() => {
    let disposed = false;
    let stop = () => {};
    augmentApi.getStatus().then(st => {if (!disposed) setStatus(st);}).catch(() => {});
    augmentApi.listenStatus(st => {if (!disposed) setStatus(st);})
      .then(unlisten => (disposed ? unlisten() : (stop = unlisten)))
      .catch(() => {});
    return () => {disposed = true; stop();};
  }, []);

  const save = next => {
    setPending(next);
    return Promise.resolve(dispatch({type: 'change-overlay', data: next})).finally(() => setPending(null));
  };

  const toggleWindow = async () => {
    if (busy) return;
    setBusy(true);
    setError(null);
    try {
      setStatus(await augmentApi.setGuideWindow(!(status?.guideVisible ?? false), false));
    } catch (err) {
      setError(err?.message ?? String(err));
    } finally {
      setBusy(false);
    }
  };

  const toggleChampSelect = async checked => {
    setError(null);
    setStatus(prev => (prev ? {...prev, showGuideInChampSelect: checked} : prev));
    try {
      setStatus(await augmentApi.setShowGuideInChampSelect(checked));
    } catch (err) {
      setError(err?.message ?? String(err));
      augmentApi.getStatus().then(setStatus).catch(() => {});
    }
  };

  const sort = useDragSort({
    count: config.panels.length,
    onMove: (from, to) => save(movePanel(config, config.panels[from].id, to)),
  });
  return <section className="panel panel-stack overlay-settings-panel" aria-labelledby="overlay-settings-title">
    <div className="setting-row">
      <h2 id="overlay-settings-title" className="panel-title">{t('overlay.settings.title')}</h2>
      <Switch id="overlay-enabled-btn" aria-label={t('overlay.settings.enable')} checked={config.enabled}
        onChange={checked => save({...config, enabled: checked})}/>
    </div>
    <span className="setting-field">{t('overlay.settings.description')}</span>

    <div {...sort.listProps} className="overlay-panel-list" role="list" aria-label={t('overlay.settings.panels')}>
      {config.panels.map((panel, index) => {
        const meta = panelMeta(panel.id);
        if (!meta) return null;
        const label = t(meta.labelKey);
        const id = `overlay-panel-${panel.id}-btn`;
        const phase = sort.rowPhase(index);
        return <div key={panel.id} role="listitem" data-sort-row="" style={sort.rowStyle(index)}
          className={`overlay-panel-item${panel.enabled ? '' : ' is-off'}${phase ? ` is-${phase}` : ''}`}>
          <button type="button" className="overlay-sort-handle" {...sort.handleProps(index)}
            aria-label={t('overlay.settings.drag', {panel: label})} title={t('overlay.settings.drag', {panel: label})}>
            <HolderOutlined aria-hidden="true"/>
          </button>
          <label htmlFor={id} className="overlay-panel-item-text">
            <strong>{label}</strong>
            <span>{t(meta.whenKey)}</span>
          </label>
          <Switch id={id} size="small" aria-label={t('overlay.settings.showPanel', {panel: label})}
            checked={panel.enabled} disabled={!config.enabled}
            onChange={checked => save(setPanelEnabled(config, panel.id, checked))}/>
        </div>;
      })}
    </div>

    <div className="setting-row">
      <span className="overlay-setting-label">
        <label htmlFor="augment-champ-select-guide-btn">{t('overlay.settings.showInChampSelect')}</label>
        <HelpBadge label={t('overlay.settings.showInChampSelectHelpLabel')} title={t('overlay.settings.showInChampSelect')}
          lines={[t('overlay.settings.showInChampSelectHelp1'), t('overlay.settings.showInChampSelectHelp2')]}/>
      </span>
      <Switch id="augment-champ-select-guide-btn" size="small" aria-label={t('overlay.settings.showInChampSelect')}
        checked={status?.showGuideInChampSelect ?? true} disabled={!config.enabled} onChange={toggleChampSelect}/>
    </div>

    {error && <div className="augment-home-error" role="alert">{error}</div>}

    <div className="action-row">
      <Button type={status?.guideVisible ? undefined : 'primary'} disabled={busy} onClick={toggleWindow}>
        {t(status?.guideVisible ? 'overlay.settings.close' : 'overlay.settings.open')}
      </Button>
      <span className="setting-field">{t('overlay.settings.openHint')}</span>
    </div>
  </section>;
}

export default withErrorBoundary(OverlaySettingsCard);
