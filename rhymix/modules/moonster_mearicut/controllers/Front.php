<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use Context;
use Rhymix\Modules\Moonster_mearicut\Models\Config;
use Rhymix\Modules\Moonster_mearicut\Models\License;
use Rhymix\Modules\Moonster_mearicut\Models\Ticket;

/**
 * 회원 화면
 */
class Front extends Base
{
	public function dispMoonster_mearicutIndex()
	{
		// /mearicut 으로 바로 들어오면 act 가 비어 있어, moonster_hub 레이아웃이 모듈 화면 대신 사이트 첫 화면을 그린다
		Context::set('act', $this->act);
		$view = new \stdClass;
		$view->logged = (bool)$this->user->member_srl;
		$view->denied = '';
		$view->expire = '';
		if ($view->logged)
		{
			$license = License::check((int)$this->user->member_srl);
			$view->denied = $license['ok'] ? '' : lang('moonster_mearicut.deny_' . $license['error']);
			$view->expire = $license['expire'];
		}
		$view->download_url = Config::getConfig()->download_url;
		$view->here = $this->mid ? getNotEncodedUrl('', 'mid', $this->mid) : getNotEncodedUrl('', 'module', 'moonster_mearicut', 'act', 'dispMoonster_mearicutIndex');
		Context::set('mrc', $view);
		$this->setTemplatePath($this->module_path . 'views/');
		$this->setTemplateFile('index');
	}

	/**
	 * 실행 버튼. 사이트 주소는 링크에 넣지 않는다 (앱에 정해진 사이트만 믿으므로 남의 사이트가 앱을 속일 수 없음)
	 */
	public function procMoonster_mearicutLaunch()
	{
		$member_srl = (int)$this->user->member_srl;
		$license = License::check($member_srl);
		if (!$license['ok'])
		{
			self::_deny($license['error']);
		}
		$ticket = Ticket::create($member_srl);
		if ($ticket === null)
		{
			self::_deny('server');
		}
		self::_send(['ok' => true, 'url' => 'mearicut://launch?ticket=' . $ticket]);
	}
}
