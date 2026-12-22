<?php

namespace Rhymix\Modules\Moonster_mearicut\Controllers;

use Context;
use MemberModel;
use ModuleModel;
use Rhymix\Modules\Moonster_mearicut\Models\Config;
use Rhymix\Modules\Moonster_mearicut\Models\License;
use Rhymix\Modules\Moonster_mearicut\Models\Pc;
use Rhymix\Modules\Moonster_mearicut\Models\Sign;

/**
 * 관리자: 사용 제한 설정, 회원별 설정, 등록된 PC
 */
class Admin extends Base
{
	public function dispMoonster_mearicutAdminConfig()
	{
		Context::set('mrc_config', Config::getConfig());
		Context::set('mrc_default_url', Config::DOWNLOAD_URL);
		Context::set('mrc_groups', MemberModel::getGroups());
		Context::set('mrc_version', ModuleModel::getModuleInfoXml('moonster_mearicut')->version ?? '');
		Context::set('mrc_public_key', Sign::publicKey());
		Context::set('mrc_page', getFullUrl('', 'mid', Install::MID));

		$members = License::getList();
		$pcs = Pc::getList();
		$names = [];
		foreach (array_merge($members, $pcs) as $row)
		{
			$srl = (int)$row->member_srl;
			if (!isset($names[$srl]))
			{
				$info = MemberModel::getMemberInfoByMemberSrl($srl);
				$names[$srl] = empty($info->member_srl) ? lang('moonster_mearicut.gone_member') : $info->nick_name . ' (' . $info->user_id . ')';
			}
		}
		Context::set('mrc_members', $members);
		Context::set('mrc_pcs', $pcs);
		Context::set('mrc_names', $names);
		$this->setTemplatePath($this->module_path . 'views/admin/');
		$this->setTemplateFile('config');
	}

	public function procMoonster_mearicutAdminSaveConfig()
	{
		$url = trim((string)Context::get('download_url'));
		if ($url !== '' && !preg_match('#^https://#i', $url))
		{
			return new \BaseObject(-1, 'moonster_mearicut.msg_bad_url');
		}
		// 빈 칸을 0 으로 보면 PC 수 제한이 풀린다
		$pc_limit = trim((string)Context::get('pc_limit'));
		$pass_hours = trim((string)Context::get('pass_hours'));
		if (!ctype_digit($pc_limit) || !ctype_digit($pass_hours))
		{
			return new \BaseObject(-1, 'moonster_mearicut.msg_bad_number');
		}
		$config = new \stdClass;
		$config->enabled = Context::get('enabled') === 'Y';
		$config->groups = array_values(array_filter(array_map('intval', (array)Context::get('groups'))));
		$config->pc_limit = min(100, max(0, (int)$pc_limit));
		$config->pass_hours = min(720, max(0, (int)$pass_hours));
		$config->direct_open = Context::get('direct_open') === 'Y';
		$config->download_url = $url === Config::DOWNLOAD_URL ? '' : $url;
		$output = Config::setConfig($config);
		return $output->toBool() ? $this->_done() : $output;
	}

	public function procMoonster_mearicutAdminSaveMember()
	{
		$who = trim((string)Context::get('who'));
		$member = strpos($who, '@') !== false ? MemberModel::getMemberInfoByEmailAddress($who) : MemberModel::getMemberInfoByUserID($who);
		if ($who === '' || !$member || empty($member->member_srl))
		{
			return new \BaseObject(-1, 'moonster_mearicut.msg_no_member');
		}
		$expire = preg_replace('/[^0-9]/', '', (string)Context::get('expire_date'));
		if ($expire !== '' && (strlen($expire) !== 8 || !checkdate((int)substr($expire, 4, 2), (int)substr($expire, 6, 2), (int)substr($expire, 0, 4))))
		{
			return new \BaseObject(-1, 'moonster_mearicut.msg_bad_date');
		}
		$output = License::save((int)$member->member_srl, (string)Context::get('rule'), $expire, (int)Context::get('pc_limit'), trim((string)Context::get('memo')));
		return $output->toBool() ? $this->_done('members') : $output;
	}

	public function procMoonster_mearicutAdminDeleteMember()
	{
		License::delete((int)Context::get('target_srl'));
		return $this->_done('members');
	}

	public function procMoonster_mearicutAdminPc()
	{
		$pc_srl = (int)Context::get('pc_srl');
		switch (Context::get('do'))
		{
			case 'block': Pc::setBlocked($pc_srl, true); break;
			case 'allow': Pc::setBlocked($pc_srl, false); break;
			case 'delete': Pc::delete($pc_srl); break;
			default: return new \BaseObject(-1, 'msg_invalid_request');
		}
		return $this->_done('pcs');
	}

	private function _done(string $anchor = '')
	{
		$this->setMessage('success_updated');
		$this->setRedirectUrl(getNotEncodedUrl('', 'module', 'admin', 'act', 'dispMoonster_mearicutAdminConfig') . ($anchor ? '#' . $anchor : ''));
	}
}
